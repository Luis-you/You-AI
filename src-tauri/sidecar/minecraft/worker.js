/**
 * you_ai Minecraft 化身 sidecar（mineflayer）。
 *
 * stdio JSONL 协议（每行一条 JSON）：
 *   入：{ type: 'command', id, action, payload }
 *   出：{ type: 'response', id, ok, data|error } | { type: 'event', event }
 *
 * action：discover / connect / disconnect / status / snapshot / say /
 *         follow / stop / execute-action(goto|come|mine|equip|craft|attack|
 *         place|give|look|smelt|chest|build|fill|dig|sleep|eat|fish|explore) /
 *         cancel-action
 * event：chat / players / disconnected / death / log / oxygen-danger / food-shortage
 *
 * 设计借鉴 minecraft-numen（Dwinovo）：工具结果带「教学式反馈」（失败时告诉模型
 * 在 Minecraft 里正确的做法是什么），感知用自我中心语义字符网格而非裸坐标列表。
 */

const readline = require('node:readline');
const dgram = require('node:dgram');
const net = require('node:net');

const LAN_MULTICAST_ADDRESS = '224.0.2.60';
const LAN_MULTICAST_PORT = 4445;
const DISCOVERY_TIMEOUT_MS = 1500;

let bot = null;
let followTarget = null;
let followTimer = null;
let collecting = null; // { block, requested, collected }
let lastDeath = null; // { x, y, z } 死亡点：重生后自动走回捡装备（借鉴 numen 死亡回归）
let spawnedOnce = false; // 区分首次进世界与死亡重生
let lastProgressChatAt = 0; // 采集进度游戏内播报节流
let buildCancelled = false; // cancel-action 置位，建造循环每块检查一次
// 位置记忆：见过/放过的工作台、熔炉、箱子（numen「记得用过的工作台，下次直接走回去」）。
const rememberedPlaces = new Map(); // name -> { name, x, y, z }

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

// 放置方块时的六个候选依附面（先脚下/头顶，再四侧）。
const FACE_OFFSETS = [
  [0, -1, 0],
  [0, 1, 0],
  [1, 0, 0],
  [-1, 0, 0],
  [0, 0, 1],
  [0, 0, -1],
];

function send(message) {
  process.stdout.write(JSON.stringify(message) + '\n');
}

function respond(id, ok, dataOrError) {
  if (ok) send({ type: 'response', id, ok: true, data: dataOrError ?? null });
  else send({ type: 'response', id, ok: false, error: String(dataOrError) });
}

function emitEvent(event) {
  send({ type: 'event', event });
}

function log(level, message) {
  emitEvent({ kind: 'log', level, message: String(message) });
}

// ---------- LAN 发现 ----------

function decodeLan(buffer) {
  try {
    return new TextDecoder('utf-8', { fatal: true }).decode(buffer);
  } catch {
    return new TextDecoder('gb18030').decode(buffer);
  }
}

function probeTcp(host, port) {
  return new Promise((resolve) => {
    const socket = net.createConnection({ host, port });
    let settled = false;
    const finish = (ok) => {
      if (settled) return;
      settled = true;
      socket.destroy();
      resolve(ok);
    };
    socket.setTimeout(600);
    socket.once('connect', () => finish(true));
    socket.once('timeout', () => finish(false));
    socket.once('error', () => finish(false));
  });
}

async function discoverRooms() {
  const announcements = await new Promise((resolve, reject) => {
    const socket = dgram.createSocket({ type: 'udp4', reuseAddr: true });
    const found = [];
    const timer = setTimeout(() => {
      socket.close();
      resolve(found);
    }, DISCOVERY_TIMEOUT_MS);
    socket.on('error', (error) => {
      clearTimeout(timer);
      socket.close();
      reject(error);
    });
    socket.on('message', (buffer, remote) => {
      found.push({ message: decodeLan(buffer), sourceAddress: remote.address });
    });
    socket.bind(LAN_MULTICAST_PORT, () => socket.addMembership(LAN_MULTICAST_ADDRESS));
  });

  const byPort = new Map();
  for (const announcement of announcements) {
    const match = /^\[MOTD\]([\s\S]*?)\[\/MOTD\]\[AD\](\d+)\[\/AD\]$/.exec(announcement.message.trim());
    if (!match) continue;
    const port = Number(match[2]);
    if (!Number.isInteger(port) || port < 1 || port > 65535 || byPort.has(port)) continue;
    byPort.set(port, { motd: match[1].trim(), advertisedHost: announcement.sourceAddress, port });
  }

  const rooms = [];
  for (const room of byPort.values()) {
    let host = room.advertisedHost;
    if (await probeTcp('127.0.0.1', room.port)) host = '127.0.0.1';
    else if (!(await probeTcp(room.advertisedHost, room.port))) continue;
    rooms.push({ motd: room.motd, host, port: room.port });
  }
  return rooms;
}

// ---------- Bot 连接与反射 ----------

function connect(payload) {
  if (bot) throw new Error('已连接，先 disconnect。');
  const mineflayer = require('mineflayer');
  const pathfinder = require('mineflayer-pathfinder');
  const collectBlock = require('mineflayer-collectblock');
  const pvp = require('mineflayer-pvp');
  const autoEat = require('mineflayer-auto-eat');

  // 插件导出形态跨版本不一（函数 / { plugin }）：统一解析，失败的跳过并告警，
  // 不让单个插件毁掉整个连接。
  function safeLoadPlugin(mod, name) {
    const fn =
      (typeof mod === 'function' && mod) ||
      (mod && typeof mod.plugin === 'function' && mod.plugin) ||
      (mod && typeof mod.default === 'function' && mod.default);
    if (!fn) {
      log('warn', `插件 ${name} 导出形态不识别，已跳过`);
      return;
    }
    try {
      bot.loadPlugin(fn);
    } catch (error) {
      log('warn', `插件 ${name} 加载失败：${error.message}`);
    }
  }

  const username = (payload && payload.username) || 'Arona';
  const host = (payload && payload.host) || '127.0.0.1';
  const port = Number(payload && payload.port) || 25565;

  bot = mineflayer.createBot({
    host,
    port,
    username,
    auth: 'offline',
    version: false,
  });
  const thisBot = bot;
  let settled = false;
  safeLoadPlugin(pathfinder, 'pathfinder');
  safeLoadPlugin(collectBlock, 'collectblock');
  safeLoadPlugin(pvp, 'pvp');
  safeLoadPlugin(autoEat, 'auto-eat');

  // 低氧状态机：进入低氧只发一次事件，恢复后重置（否则每 physicsTick 刷屏）。
  let oxygenLow = false;
  let oxygenJumpTimer = null;

  bot.once('spawn', () => {
    if (bot !== thisBot || settled) return;
    const movements = new pathfinder.Movements(bot);
    movements.canDig = true;
    bot.pathfinder.setMovements(movements);
    try {
      const eater = bot.autoEat;
      if (eater && eater.setOpts) eater.setOpts({ priority: 'foodPoints', startAt: 14 });
    } catch (error) {
      log('warn', `auto-eat 配置失败：${error.message}`);
    }
    emitEvent({ kind: 'log', level: 'info', message: `已进入世界：${host}:${port}（${username}）` });
  });

  bot.on('chat', (player, message) => {
    if (player === bot?.username) return;
    emitEvent({ kind: 'chat', player, message: String(message) });
  });
  bot.on('playerJoined', () => emitEvent({ kind: 'players', players: playerList() }));
  bot.on('playerLeft', () => emitEvent({ kind: 'players', players: playerList() }));
  bot.on('death', () => {
    const position = bot?.entity ? vectorToPlain(bot.entity.position) : undefined;
    if (position) lastDeath = position;
    emitEvent({ kind: 'death', position });
  });
  // 死亡回归：重生后自动走回死亡点捡掉落物（首次进世界不触发）。
  bot.on('spawn', () => {
    if (bot !== thisBot) return;
    if (!spawnedOnce) {
      spawnedOnce = true;
      return;
    }
    if (!lastDeath) return;
    const target = lastDeath;
    lastDeath = null;
    setTimeout(async () => {
      if (!bot || bot !== thisBot) return;
      try {
        bot.chat('我回来了，去捡掉落物。');
        await gotoPosition(target.x, target.y, target.z);
      } catch (error) {
        log('warn', `死亡回归失败：${error.message}`);
      }
    }, 1500);
  });
  bot.on('health', () => {
    if (bot && bot.food <= 6) emitEvent({ kind: 'food-shortage', food: bot.food });
  });
  bot.on('end', (reason) => {
    emitEvent({ kind: 'disconnected', reason: String(reason || '连接关闭') });
    cleanupBotState();
  });
  bot.on('error', (error) => {
    const raw = String(error && error.message ? error.message : error);
    // 服务端版本过新（如 26.x）时给出可行动的中文提示，而不是裸协议报错。
    const versionMatch = /Server version '([^']+)' is not supported\. Latest supported version is '([^']+)'/.exec(raw);
    const reason = versionMatch
      ? `游戏版本 ${versionMatch[1]} 暂不支持（化身引擎最高支持 ${versionMatch[2]}）。请在启动器里安装并进入 ${versionMatch[2]} 版本的世界后重试。`
      : raw;
    emitEvent({ kind: 'disconnected', reason });
    cleanupBotState();
  });
  // 水下氧气反射：低氧时向上游，恢复后停止。
  bot.on('physicsTick', () => {
    if (bot !== thisBot || !bot.entity) return;
    const low = bot.oxygenLevel !== undefined && bot.oxygenLevel <= 10;
    if (low && !oxygenLow) {
      oxygenLow = true;
      emitEvent({
        kind: 'oxygen-danger',
        recovered: false,
        oxygen: bot.oxygenLevel,
        method: 'surface',
        position: vectorToPlain(bot.entity.position),
      });
      oxygenJumpTimer = setInterval(() => {
        if (!bot || !bot.entity) return;
        bot.setControlState('jump', true);
        setTimeout(() => bot && bot.setControlState('jump', false), 400);
      }, 500);
    } else if (!low && oxygenLow) {
      oxygenLow = false;
      if (oxygenJumpTimer) clearInterval(oxygenJumpTimer);
      oxygenJumpTimer = null;
    }
  });
  // 简单防御反射：6 格内敌对生物优先攻击；目标跑远（>12 格）或死亡则脱离，防止无限追击。
  let defenseTick = 0;
  bot.on('physicsTick', () => {
    if (bot !== thisBot || !bot.entity) return;
    defenseTick = (defenseTick + 1) % 10; // 每 10 tick（约 0.5s）扫一次，降 CPU。
    if (defenseTick !== 1) return;
    const target = bot.pvp.target;
    if (target) {
      if (!target.isValid || target.position.distanceTo(bot.entity.position) > 12) bot.pvp.stop();
      return;
    }
    const hostile = bot.nearestEntity((entity) => {
      const kind = entity.kind;
      return kind === 'Hostile mobs' && entity.position.distanceTo(bot.entity.position) <= 6;
    });
    if (hostile) bot.pvp.attack(hostile);
  });

  return new Promise((resolve, reject) => {
    const timeout = setTimeout(() => {
      if (settled) return;
      settled = true;
      // 超时必须清场：否则僵尸 bot 继续握手，重试 connect 撞「已连接」且与 Rust 状态分裂。
      try { if (bot === thisBot) thisBot.quit(); } catch { /* 忽略 */ }
      cleanupBotState();
      reject(new Error('连接超时（20 秒）。'));
    }, 20_000);
    bot.once('spawn', () => {
      if (settled || bot !== thisBot) return;
      settled = true;
      clearTimeout(timeout);
      resolve(statusView());
    });
    bot.once('error', (error) => {
      if (settled) return;
      settled = true;
      clearTimeout(timeout);
      reject(new Error(error.message || String(error)));
    });
  });
}

function cleanupBotState() {
  if (followTimer) clearInterval(followTimer);
  followTimer = null;
  followTarget = null;
  collecting = null;
  lastDeath = null;
  spawnedOnce = false;
  rememberedPlaces.clear();
  bot = null;
}

function requireBot() {
  if (!bot) throw new Error('尚未连接 Minecraft 世界。');
  return bot;
}

function vectorToPlain(vec) {
  return { x: Math.round(vec.x * 10) / 10, y: Math.round(vec.y * 10) / 10, z: Math.round(vec.z * 10) / 10 };
}

function playerList() {
  if (!bot) return [];
  return Object.keys(bot.players).filter((name) => name !== bot.username);
}

function statusView() {
  if (!bot) return { connected: false, players: [], behavior: followTarget ? { kind: 'follow', player: followTarget } : { kind: 'idle' } };
  const behavior = collecting
    ? { kind: 'collect', ...collecting }
    : followTarget
      ? { kind: 'follow', player: followTarget }
      : { kind: 'idle' };
  return {
    connected: true,
    username: bot.username,
    health: bot.health,
    food: bot.food,
    players: playerList(),
    behavior,
    position: bot.entity ? vectorToPlain(bot.entity.position) : undefined,
  };
}

function snapshot() {
  const current = requireBot();
  const position = current.entity.position;
  const inventory = current.inventory.items().map((item) => ({ name: item.name, count: item.count }));
  const entities = Object.values(current.entities)
    .filter((entity) => entity !== current.entity && entity.position.distanceTo(position) <= 16)
    .slice(0, 12)
    .map((entity) => ({
      name: entity.name || entity.displayName || 'unknown',
      kind: entity.kind,
      distance: Math.round(entity.position.distanceTo(position) * 10) / 10,
    }));
  const origin = current.entity.position.floored();
  return {
    position: vectorToPlain(position),
    health: current.health,
    food: current.food,
    oxygen: current.oxygenLevel,
    time: current.time.timeOfDay,
    isDay: current.time.timeOfDay < 13000,
    isRaining: Boolean(current.isRaining),
    inventory,
    nearbyEntities: entities,
    players: playerList(),
    // 位置记忆：见过/放过的生产设施（含相对方向距离），死了/走丢了也能找回来。
    rememberedPlaces: [...rememberedPlaces.values()].map((place) => ({
      ...place,
      direction: directionOf(place.x - origin.x, place.z - origin.z),
      distance: Math.round(Math.hypot(place.x - origin.x, place.z - origin.z)),
    })),
    lastDeath,
    // 自我中心语义网格：17×17，@=自己（中心），行从北(-z)到南(+z)，列从西(-x)到东(+x)。
    grid: {
      radius: GRID_RADIUS,
      legend:
        '@=自己 P=玩家 M=敌对生物 a=友好生物 T=树干 l=树叶 o=矿石 ~=水 !=岩浆 #=石头等固体 .=泥土/草/沙 W=工作台 F=熔炉 C=箱子 B=床 i=火把 =木板 v=作物 ,=花草等附着物 空格=空气',
      rows: semanticGrid(current),
    },
    notableBlocks: notableBlocks(current),
  };
}

// ---------- 教学式反馈（借鉴 numen：错误信息教会模型 Minecraft 的正确玩法） ----------

function teach(action, error) {
  const message = error && error.message ? error.message : String(error);
  const lower = message.toLowerCase();
  let hint = null;
  if (/harvest|no tool|cannot dig|can't dig|too hard|dig/i.test(lower)) {
    hint =
      '这块挖不动或太慢：徒手效率极低或不掉落。先 equip 背包里的镐/斧/锹；没有工具就 craft 一把（木镐=3 木板+2 木棍，需要工作台）。';
  } else if (/crafting table|工作台/i.test(lower)) {
    hint =
      '这个配方需要工作台：背包里有 crafting_table 就用 place 放下再合成；没有就先 collect 橡木（oak_log）→ craft 木板（oak_planks）→ craft 工作台。';
  } else if (/recipe|unknown item|未知物品/i.test(lower)) {
    hint =
      '配方或物品名不对：物品必须用英文 ID（如 torch、wooden_pickaxe、iron_sword）。先 snapshot 看背包里有什么材料。';
  } else if (/cannot find block|找不到方块|no block/i.test(lower)) {
    hint =
      '附近找不到目标方块：用 snapshot 看自我中心网格和 notableBlocks 里的方向距离，先 goto 走近再试。';
  } else if (/path|timeout|超时/i.test(lower)) {
    hint = '走不过去或太慢：可能被墙/水/落差挡住。先 snapshot 看网格找缺口，或分段 goto 中途坐标。';
  } else if (/cannot see|not in view/i.test(lower)) {
    hint = '看不到目标方块：先 look 朝向它或 goto 走近再操作。';
  } else if (/inventory|背包|no item|didn't have/i.test(lower)) {
    hint = '背包里没有这个物品：先 snapshot 确认背包内容，缺材料就先 collect/mine 采集。';
  }
  return hint ? `${message}\n提示：${hint}` : message;
}

// ---------- 感知：自我中心语义字符网格（借鉴 numen 的空间表征） ----------

const GRID_RADIUS = 8;
const GRID_SCAN_UP = 3;
const GRID_SCAN_DOWN = 8;

function blockChar(block) {
  if (!block || block.name === 'air' || block.name === 'cave_air' || block.name === 'void_air') return ' ';
  const name = block.name;
  if (name.includes('water')) return '~';
  if (name.includes('lava')) return '!';
  if (name === 'crafting_table') return 'W';
  if (name.includes('furnace') || name.includes('smoker') || name.includes('blast')) return 'F';
  if (name.includes('chest') || name.includes('barrel')) return 'C';
  if (name.endsWith('_bed')) return 'B';
  if (name.endsWith('_log') || name.endsWith('_stem') || name === 'bamboo_block') return 'T';
  if (name.includes('leaves')) return 'l';
  if (name.endsWith('_ore') || name.includes('ancient_debris')) return 'o';
  if (name.includes('torch') || name.includes('lantern')) return 'i';
  if (name.includes('planks')) return '=';
  if (
    name.includes('wheat') ||
    name.includes('carrot') ||
    name.includes('potato') ||
    name.includes('beetroot') ||
    name.includes('crop')
  )
    return 'v';
  if (
    name === 'grass_block' ||
    name === 'dirt' ||
    name === 'dirt_path' ||
    name === 'farmland' ||
    name === 'sand' ||
    name === 'gravel' ||
    name.includes('podzol') ||
    name.includes('mycelium')
  )
    return '.';
  if (name.includes('glass')) return '0';
  // 其余实体方块（石头/深板岩/圆石/砖等）。
  if (block.boundingBox === 'block') return '#';
  // 非整方块（花、草、台阶、告示牌等）：视为可穿行的地表附着物。
  return ',';
}

function semanticGrid(current) {
  const origin = current.entity.position.floored();
  const rows = [];
  for (let dz = -GRID_RADIUS; dz <= GRID_RADIUS; dz++) {
    let row = '';
    for (let dx = -GRID_RADIUS; dx <= GRID_RADIUS; dx++) {
      let char = '?';
      // 每列从上往下找第一个非空气方块（地表高度自适应）。
      for (let dy = GRID_SCAN_UP; dy >= -GRID_SCAN_DOWN; dy--) {
        const block = current.blockAt(origin.offset(dx, dy, dz));
        const mapped = blockChar(block);
        if (mapped !== ' ') {
          char = mapped;
          break;
        }
        if (dy === -GRID_SCAN_DOWN) char = ' ';
      }
      row += char;
    }
    rows.push(row);
  }
  // 实体覆盖层：玩家 P、敌对 M、友好 a、自己 @（中心）。
  for (const entity of Object.values(current.entities)) {
    if (!entity || !entity.position) continue;
    const floored = entity.position.floored();
    const dx = floored.x - origin.x;
    const dz = floored.z - origin.z;
    if (Math.abs(dx) > GRID_RADIUS || Math.abs(dz) > GRID_RADIUS) continue;
    let mark = null;
    if (entity === current.entity) mark = '@';
    else if (entity.type === 'player') mark = 'P';
    else if (entity.kind === 'Hostile mobs') mark = 'M';
    else if (entity.kind === 'Passive mobs' || entity.kind === 'Animals') mark = 'a';
    if (!mark) continue;
    const rowIndex = dz + GRID_RADIUS;
    rows[rowIndex] = rows[rowIndex].slice(0, dx + GRID_RADIUS) + mark + rows[rowIndex].slice(dx + GRID_RADIUS + 1);
  }
  return rows;
}

function directionOf(dx, dz) {
  // Minecraft：-z 为北。
  const parts = [];
  if (dz < -1) parts.push('北');
  else if (dz > 1) parts.push('南');
  if (dx > 1) parts.push('东');
  else if (dx < -1) parts.push('西');
  return parts.length ? parts.join('') : '就在附近';
}

const NOTABLE_PATTERN =
  /(_ore$|ancient_debris|^crafting_table$|furnace|chest|barrel|_bed$|spawner|_log$|sweet_berry|pumpkin|melon)/;

function notableBlocks(current) {
  const origin = current.entity.position.floored();
  const mcData = require('minecraft-data')(current.version);
  const matches = [];
  // 对几类高价值方块各搜一次，比全表扫描快得多。
  const ids = Object.values(mcData.blocksByName)
    .filter((block) => NOTABLE_PATTERN.test(block.name))
    .map((block) => block.id);
  if (ids.length === 0) return matches;
  const found = current.findBlocks({ matching: ids, maxDistance: 24, count: 24 });
  for (const position of found) {
    const block = current.blockAt(position);
    if (!block) continue;
    const dx = position.x - origin.x;
    const dz = position.z - origin.z;
    // 附近的生产设施顺手记入位置记忆（下次合成/熔炼直接走回去）。
    if (
      (block.name === 'crafting_table' || block.name.includes('furnace') || block.name === 'chest' || block.name === 'barrel') &&
      Math.abs(dx) <= 8 &&
      Math.abs(dz) <= 8
    ) {
      rememberedPlaces.set(block.name, { name: block.name, x: position.x, y: position.y, z: position.z });
    }
    matches.push({
      name: block.name,
      direction: directionOf(dx, dz),
      distance: Math.round(Math.sqrt(dx * dx + dz * dz)),
      dy: position.y - origin.y,
      x: position.x,
      y: position.y,
      z: position.z,
    });
  }
  matches.sort((a, b) => a.distance - b.distance);
  return matches.slice(0, 12);
}

// ---------- 行动 ----------

function follow(player) {
  const current = requireBot();
  if (!current.players[player]) throw new Error(`找不到玩家 ${player}。`);
  stopFollow();
  followTarget = player;
  const pathfinder = require('mineflayer-pathfinder');
  // 每轮取最新实体引用：玩家重登/传送后旧实体引用会失效。
  followTimer = setInterval(() => {
    if (!bot || !bot.entity || !bot.players[player] || !bot.players[player].entity) return;
    const target = bot.players[player].entity;
    const goal = new pathfinder.goals.GoalFollow(target, 2);
    bot.pathfinder.setGoal(goal);
  }, 1000);
  return { following: player };
}

function stopFollow() {
  if (followTimer) clearInterval(followTimer);
  followTimer = null;
  followTarget = null;
  if (bot) bot.pathfinder.setGoal(null);
  return { stopped: true };
}

async function gotoPosition(x, y, z) {
  const current = requireBot();
  const pathfinder = require('mineflayer-pathfinder');
  const goal = new pathfinder.goals.GoalNear(Number(x), Number(y), Number(z), 1);
  await current.pathfinder.goto(goal);
  return { arrived: true, position: vectorToPlain(current.entity.position) };
}

async function comeToPlayer(player) {
  const current = requireBot();
  const target = current.players[player] && current.players[player].entity;
  if (!target) throw new Error(`找不到玩家 ${player}。`);
  const position = target.position;
  return gotoPosition(position.x, position.y, position.z);
}

/// 挖掘前自动装备最合适的工具（借鉴 numen「选对工具」）。
/// 返回实际装备的物品名；没有可用工具返回 null（不报错，徒手也能挖软方块）。
async function equipBestToolFor(current, blockType) {
  const harvest = blockType.harvestTools;
  if (!harvest) return null;
  const items = current.inventory.items();
  for (const toolId of Object.keys(harvest)) {
    const tool = items.find((item) => item.type === Number(toolId));
    if (tool) {
      try {
        await current.equip(tool, 'hand');
        return tool.name;
      } catch {
        return null;
      }
    }
  }
  return null;
}

async function collectBlocks(blockName, count) {
  const current = requireBot();
  const requested = Math.max(1, Math.min(Number(count) || 1, 64));
  collecting = { block: blockName, requested, collected: 0 };
  try {
    const mcData = require('minecraft-data')(current.version);
    const blockType = mcData.blocksByName[blockName];
    if (!blockType) throw new Error(`未知方块：${blockName}（用英文 ID，如 oak_log、stone、iron_ore）`);
    const equipped = await equipBestToolFor(current, blockType);
    if (blockType.harvestTools && Object.keys(blockType.harvestTools).length > 0 && !equipped) {
      emitEvent({
        kind: 'log',
        level: 'info',
        message: `背包里没有适合挖 ${blockName} 的工具，徒手尝试中（可能不掉落）。`,
      });
    }
    let remaining = requested;
    while (remaining > 0) {
      // 先近后远：24 格内找不到再放宽到 64（远距离开路容易卡死/超时）。
      const batch = Math.min(remaining, 8);
      let found = current.findBlocks({
        matching: (block) => block.type === blockType.id,
        maxDistance: 24,
        count: batch,
      });
      if (found.length === 0) {
        found = current.findBlocks({
          matching: (block) => block.type === blockType.id,
          maxDistance: 64,
          count: batch,
        });
      }
      if (found.length === 0) break;
      const targets = found.map((position) => current.blockAt(position));
      // 单批 75 秒兜底：pathfinder 卡死时保留已采成果返回，不吞掉整次任务。
      try {
        await Promise.race([
          current.collectBlock.collect(targets),
          sleep(75_000).then(() => {
            throw new Error('batch-timeout');
          }),
        ]);
      } catch (error) {
        if (error.message === 'batch-timeout') {
          emitEvent({ kind: 'log', level: 'warn', message: `本批采集超时，已采 ${collecting.collected} 个，提前收尾。` });
          try {
            current.pathfinder.setGoal(null);
          } catch {
            /* 忽略 */
          }
          break;
        }
        throw error;
      }
      const got = targets.length;
      collecting.collected += got;
      remaining -= got;
      emitEvent({ kind: 'log', level: 'info', message: `采集进度 ${collecting.collected}/${requested}（${blockName}）` });
      // 长任务游戏内自动播报（15s 节流）：玩家看得到化身在干活，不会以为它死了。
      const now = Date.now();
      if (remaining > 0 && now - lastProgressChatAt > 15_000) {
        lastProgressChatAt = now;
        try {
          current.chat(`采集中：${blockName} ${collecting.collected}/${requested}`);
        } catch {
          /* 聊天失败不影响采集 */
        }
      }
    }
    return { block: blockName, requested, collected: collecting.collected, complete: remaining <= 0 };
  } finally {
    collecting = null;
  }
}

/// 装备背包中的物品到主手（模糊匹配名称）。
async function equipItem(itemName) {
  const current = requireBot();
  const needle = String(itemName || '').toLowerCase();
  if (!needle) throw new Error('equip 需要 item 参数（物品英文 ID，如 iron_sword）。');
  const item = current
    .inventory
    .items()
    .find((entry) => entry.name === needle || entry.name.includes(needle));
  if (!item) {
    throw new Error(`背包里没有「${itemName}」。`);
  }
  await current.equip(item, 'hand');
  return { equipped: item.name, count: item.count };
}

/// 合成物品：自动寻找/放置工作台；count 为期望产物数量（自动换算合成次数）。
async function craftItem(itemName, count) {
  const current = requireBot();
  const mcData = require('minecraft-data')(current.version);
  const itemType = mcData.itemsByName[String(itemName || '')];
  if (!itemType) throw new Error(`未知物品：${itemName}（用英文 ID，如 torch、wooden_pickaxe、stick）`);
  const wanted = Math.max(1, Math.min(Number(count) || 1, 64));
  const tableBlock = mcData.blocksByName.crafting_table;
  const allRecipes = mcData.recipes[itemType.id] || [];
  if (allRecipes.length === 0) {
    throw new Error(`${itemType.name} 无法合成（它只能通过采集/熔炼/交易获得）。`);
  }

  let table = current.findBlock({ matching: tableBlock.id, maxDistance: 6 });
  let recipes = current.recipesFor(itemType.id, null, wanted, table || null);
  if (recipes.length === 0 && !table && allRecipes.every((recipe) => recipe.requiresTable)) {
    // 配方确实需要工作台：背包里有就自动放下。
    const spare = current.inventory.items().find((entry) => entry.name === 'crafting_table');
    if (spare) {
      await placeBlockAt('crafting_table', null);
      table = current.findBlock({ matching: tableBlock.id, maxDistance: 6 });
      recipes = current.recipesFor(itemType.id, null, wanted, table || null);
    }
    if (!table) throw new Error('合成它必须有工作台：先 craft oak_planks 再 craft crafting_table 并 place 放下。');
  }
  if (recipes.length === 0) {
    // 能合成但材料不够：从配方 delta 算出具体缺什么（delta 负数项 = 消耗）。
    const recipe = allRecipes.find((entry) => table || !entry.requiresTable) || allRecipes[0];
    const deficits = [];
    for (const delta of recipe.delta || []) {
      if (delta.count >= 0) continue;
      const ingredient = mcData.items[delta.id];
      const need = -delta.count * wanted;
      const have = current
        .inventory
        .items()
        .filter((entry) => entry.type === delta.id)
        .reduce((sum, entry) => sum + entry.count, 0);
      if (have < need) deficits.push(`${ingredient ? ingredient.name : `#${delta.id}`} 需要 ${need} 个、背包只有 ${have} 个`);
    }
    const detail = deficits.length > 0 ? deficits.join('；') : '材料不足';
    throw new Error(`材料不足：合成 ${wanted} 个 ${itemType.name} —— ${detail}。先 mine/collect 补齐原料再合成。`);
  }
  // bot.craft 的 count 是「合成次数」不是产物数：按每次产出换算。
  const recipe = recipes[0];
  const perCraft = Math.max(1, recipe.resultCount || 1);
  const times = Math.ceil(wanted / perCraft);
  await current.craft(recipe, times, table || null);
  const have = current
    .inventory
    .items()
    .filter((entry) => entry.type === itemType.id)
    .reduce((sum, entry) => sum + entry.count, 0);
  return { crafted: itemType.name, requested: wanted, inInventory: have };
}

/// 攻击：指定名称实体，或默认打最近敌对生物。
async function attackTarget(targetName) {
  const current = requireBot();
  if (!current.pvp || !current.pvp.attack) throw new Error('战斗模块不可用（pvp 插件未加载）。');
  let entity = null;
  const needle = String(targetName || '').trim();
  if (needle) {
    entity = current.nearestEntity(
      (candidate) =>
        candidate !== current.entity &&
        (candidate.name === needle || candidate.username === needle || candidate.displayName === needle),
    );
    if (!entity) throw new Error(`附近找不到目标：${needle}。`);
  } else {
    entity = current.nearestEntity((candidate) => candidate.kind === 'Hostile mobs');
    if (!entity) throw new Error('附近 16 格内没有敌对生物。');
  }
  // 武器优先：自动装备背包里最好的剑/斧。
  const weapon = current
    .inventory
    .items()
    .find((item) => /_sword$/.test(item.name)) || current.inventory.items().find((item) => /_axe$/.test(item.name));
  if (weapon) {
    try {
      await current.equip(weapon, 'hand');
    } catch {
      /* 装备失败也继续徒手打 */
    }
  }
  const name = entity.name || entity.username || needle || 'hostile';
  await new Promise((resolve) => {
    const timer = setTimeout(done, 30_000);
    function done() {
      clearTimeout(timer);
      resolve();
    }
    current.pvp.once('stoppedAttacking', done);
    current.pvp.attack(entity);
  });
  return { attacked: name, health: current.health };
}

/// 放置方块：targetPos 缺省时放在面前（按朝向取水平方向）。
async function placeBlockAt(blockName, targetPos) {
  const current = requireBot();
  const item = current
    .inventory
    .items()
    .find((entry) => entry.name === blockName || entry.name.includes(String(blockName || '').toLowerCase()));
  if (!item) throw new Error(`背包里没有可放置的「${blockName}」。`);
  const feet = current.entity.position.floored();
  let target;
  if (targetPos && Number.isFinite(targetPos.x) && Number.isFinite(targetPos.y) && Number.isFinite(targetPos.z)) {
    target = feet.offset(
      Math.round(targetPos.x) - feet.x,
      Math.round(targetPos.y) - feet.y,
      Math.round(targetPos.z) - feet.z,
    );
    // 目标太远时放置必然失败，提前报可教学的错误。
    if (Math.abs(target.x - feet.x) + Math.abs(target.y - feet.y) + Math.abs(target.z - feet.z) > 8) {
      throw new Error('目标位置太远（超过 8 格）：先 goto 走近再放置。');
    }
  } else {
    const yaw = current.entity.yaw;
    // yaw=0 朝 +z（南），顺时针。
    const dx = Math.round(-Math.sin(yaw));
    const dz = Math.round(Math.cos(yaw));
    target = feet.offset(dx, 0, dz);
  }
  // 目标格必须可替换（空气/花草），从相邻固体面放置。
  const existing = current.blockAt(target);
  if (existing && existing.boundingBox === 'block') throw new Error('目标位置已被实体方块占据。');
  for (const [ox, oy, oz] of FACE_OFFSETS) {
    const reference = current.blockAt(target.offset(ox, oy, oz));
    if (!reference || reference.boundingBox !== 'block') continue;
    const face = target.offset(ox, oy, oz).minus(target).scale(-1);
    await current.equip(item, 'hand');
    await current.placeBlock(reference, face);
    // 生产设施放下去就记住位置（numen「记得用过的工作台」）。
    if (/^(crafting_table|furnace|chest|barrel)$/.test(item.name)) {
      rememberedPlaces.set(item.name, { name: item.name, x: target.x, y: target.y, z: target.z });
    }
    return { placed: item.name, x: target.x, y: target.y, z: target.z, table: item.name === 'crafting_table' ? current.blockAt(target) : undefined };
  }
  throw new Error('找不到可依附的放置面（目标周围没有固体方块）。');
}

// ---------- 建造执行器（批量放置：自动走位、缺料统计、可取消） ----------

/**
 * 按清单逐块放置。entries: [{ name, x, y, z }（绝对坐标）]，label 用于进度播报。
 * 策略：自下而上逐块执行；距离 >4.5 先 pathfind 走近；目标格是可替换附着物
 * （草/花/雪片）先挖掉再放；已是目标方块则跳过计数；缺材料的记入 missing 继续，
 * 最后统一报告缺多少——让模型能决定「先 mine 补料再继续」。
 */
async function placeBlocks(entries, label) {
  const current = requireBot();
  const pathfinder = require('mineflayer-pathfinder');
  buildCancelled = false;
  const total = entries.length;
  const missing = {};
  const failed = [];
  let placed = 0;
  let lastChat = 0;
  for (const entry of entries) {
    if (buildCancelled) {
      return { placed, total, cancelled: true, missing, failed: failed.slice(0, 5) };
    }
    const feet = current.entity.position.floored();
    const target = feet.offset(entry.x - feet.x, entry.y - feet.y, entry.z - feet.z);
    // 材料检查：没有就记账继续（不中断整栋建筑）。
    const item = current.inventory.items().find((candidate) => candidate.name === entry.name);
    if (!item) {
      missing[entry.name] = (missing[entry.name] || 0) + 1;
      continue;
    }
    const existing = current.blockAt(target);
    if (existing && existing.name === entry.name) {
      placed += 1;
      continue;
    }
    if (existing && existing.boundingBox === 'block') {
      failed.push({ x: entry.x, y: entry.y, z: entry.z, block: entry.name, reason: '被其他实体方块占据' });
      continue;
    }
    // 太远先走近（GoalNear 半径 3：放置需要 4 格内）。
    if (target.distanceTo(feet) > 4.5) {
      try {
        await current.pathfinder.goto(new pathfinder.goals.GoalNear(entry.x, entry.y, entry.z, 3));
      } catch {
        failed.push({ x: entry.x, y: entry.y, z: entry.z, block: entry.name, reason: '走不到附近' });
        continue;
      }
    }
    // 目标格是草/花等附着物：先挖掉再放。
    const nowTarget = current.blockAt(target);
    if (nowTarget && nowTarget.name !== 'air' && nowTarget.boundingBox !== 'block') {
      try {
        await current.dig(nowTarget);
      } catch {
        /* 挖不掉就试着直接放 */
      }
    }
    let done = false;
    for (const [ox, oy, oz] of FACE_OFFSETS) {
      const reference = current.blockAt(target.offset(ox, oy, oz));
      if (!reference || reference.boundingBox !== 'block') continue;
      const face = target.offset(ox, oy, oz).minus(target).scale(-1);
      try {
        await current.equip(item, 'hand');
        await current.placeBlock(reference, face);
        done = true;
        placed += 1;
        break;
      } catch {
        /* 换下一个面 */
      }
    }
    if (!done) {
      failed.push({ x: entry.x, y: entry.y, z: entry.z, block: entry.name, reason: '无可依附面' });
    }
    // 进度播报节流（20s）。
    const now = Date.now();
    if (now - lastChat > 20_000) {
      lastChat = now;
      try {
        current.chat(`建造中：${label} ${placed}/${total}`);
      } catch {
        /* 聊天失败不影响建造 */
      }
    }
  }
  return { placed, total, complete: placed === total, missing, failed: failed.slice(0, 5) };
}

/// build：模型给绝对坐标清单（≤512 块，大型建筑分多次）。
async function buildStructure(blocks) {
  if (!Array.isArray(blocks) || blocks.length === 0) {
    throw new Error('build 需要 blocks 数组：[{ "block": "oak_planks", "x": 100, "y": 64, "z": 200 }, ...]');
  }
  if (blocks.length > 512) throw new Error('单次建造最多 512 个方块：大型建筑拆成多次 build。');
  const entries = [];
  for (const raw of blocks) {
    const name = String((raw && raw.block) || '');
    if (!/^[a-z0-9_]+$/.test(name)) throw new Error(`非法方块名：${name || '(空)'}（用英文 ID，如 oak_planks）`);
    const x = Math.round(Number(raw.x));
    const y = Math.round(Number(raw.y));
    const z = Math.round(Number(raw.z));
    if (!Number.isFinite(x) || !Number.isFinite(y) || !Number.isFinite(z)) {
      throw new Error(`坐标必须是数字：${JSON.stringify(raw)}`);
    }
    entries.push({ name, x, y, z });
  }
  // 自下而上（避免悬空无依附面），同层由近及远（减少往返走位）。
  const origin = requireBot().entity.position.floored();
  entries.sort(
    (a, b) =>
      a.y - b.y ||
      (Math.abs(a.x - origin.x) + Math.abs(a.z - origin.z)) - (Math.abs(b.x - origin.x) + Math.abs(b.z - origin.z)),
  );
  return placeBlocks(entries, '清单建造');
}

/// fill：长方体填充（hollow=true 只铺外壳，适合墙体/地板/屋顶）。
async function fillVolume(args) {
  const name = String(args.block || '');
  if (!/^[a-z0-9_]+$/.test(name)) throw new Error(`非法方块名：${name || '(空)'}（用英文 ID，如 oak_planks）`);
  const coords = ['x', 'y', 'z', 'x2', 'y2', 'z2'].map((key) => Math.round(Number(args[key])));
  if (coords.some((value) => !Number.isFinite(value))) {
    throw new Error('fill 需要 x/y/z 与 x2/y2/z2 六个数字坐标（长方体对角）。');
  }
  const [x1, y1, z1, x2, y2, z2] = coords;
  const [minX, maxX] = [Math.min(x1, x2), Math.max(x1, x2)];
  const [minY, maxY] = [Math.min(y1, y2), Math.max(y1, y2)];
  const [minZ, maxZ] = [Math.min(z1, z2), Math.max(z1, z2)];
  const volume = (maxX - minX + 1) * (maxY - minY + 1) * (maxZ - minZ + 1);
  if (volume > 512) throw new Error(`单次填充最多 512 格（当前 ${volume} 格）：大型结构拆成多个 fill。`);
  const hollow = Boolean(args.hollow);
  const entries = [];
  for (let x = minX; x <= maxX; x++) {
    for (let y = minY; y <= maxY; y++) {
      for (let z = minZ; z <= maxZ; z++) {
        if (hollow && x > minX && x < maxX && y > minY && y < maxY && z > minZ && z < maxZ) continue;
        entries.push({ name, x, y, z });
      }
    }
  }
  return placeBlocks(entries, `填充 ${name}`);
}

/// 把物品丢给玩家：太远先走近，面向对方再丢。
async function giveToPlayer(player, itemName, count) {
  const current = requireBot();
  const target = current.players[player] && current.players[player].entity;
  if (!target) throw new Error(`找不到玩家 ${player}。`);
  const wanted = Math.max(1, Math.min(Number(count) || 1, 64));
  const mcData = require('minecraft-data')(current.version);
  const itemType = mcData.itemsByName[String(itemName || '')];
  if (!itemType) throw new Error(`未知物品：${itemName}（用英文 ID）。`);
  const held = current
    .inventory
    .items()
    .filter((entry) => entry.type === itemType.id)
    .reduce((sum, entry) => sum + entry.count, 0);
  if (held < wanted) throw new Error(`背包里 ${itemType.name} 只有 ${held} 个，不够 ${wanted} 个。`);
  const distance = target.position.distanceTo(current.entity.position);
  if (distance > 5) {
    await gotoPosition(target.position.x, target.position.y, target.position.z);
  }
  await current.lookAt(target.position.offset(0, target.height || 1.6, 0));
  await current.toss(itemType.id, null, wanted);
  return { gave: itemType.name, count: wanted, to: player };
}

/// 朝向：玩家或坐标。
async function lookAtTarget(payload) {
  const current = requireBot();
  let point = null;
  if (payload && payload.player) {
    const target = current.players[payload.player] && current.players[payload.player].entity;
    if (!target) throw new Error(`找不到玩家 ${payload.player}。`);
    point = target.position.offset(0, (target.height || 1.6) * 0.8, 0);
  } else if (payload && Number.isFinite(Number(payload.x)) && Number.isFinite(Number(payload.y)) && Number.isFinite(Number(payload.z))) {
    const base = current.entity.position;
    point = base.offset(Number(payload.x) - base.x, Number(payload.y) - base.y, Number(payload.z) - base.z);
  } else {
    throw new Error('look 需要 player 或 x/y/z 参数。');
  }
  await current.lookAt(point);
  return { looking: true };
}

/// 找生产设施：优先用位置记忆（验证方块还在），否则搜附近 6 格。
function findFacility(current, mcData, names) {
  const ids = names.map((name) => mcData.blocksByName[name] && mcData.blocksByName[name].id).filter(Boolean);
  for (const name of names) {
    const remembered = rememberedPlaces.get(name);
    if (remembered) {
      const block = current.blockAt(current.entity.position.floored().offset(
        remembered.x - current.entity.position.floored().x,
        remembered.y - current.entity.position.floored().y,
        remembered.z - current.entity.position.floored().z,
      ));
      if (block && ids.includes(block.type)) return block;
      rememberedPlaces.delete(name); // 记忆失效（被挖掉了），清掉。
    }
  }
  return current.findBlock({ matching: ids, maxDistance: 6 });
}

/// 熔炼：自动找/放熔炉、自动配燃料（优先煤/木炭，其次木头/木板），等产物出炉。
async function smeltItem(itemName, count) {
  const current = requireBot();
  const mcData = require('minecraft-data')(current.version);
  const inputType = mcData.itemsByName[String(itemName || '')];
  if (!inputType) throw new Error(`未知物品：${itemName}（填原料英文 ID，如 raw_iron、iron_ore、beef、sand）`);
  const wanted = Math.max(1, Math.min(Number(count) || 1, 64));
  const held = current
    .inventory
    .items()
    .filter((entry) => entry.type === inputType.id)
    .reduce((sum, entry) => sum + entry.count, 0);
  if (held < wanted) throw new Error(`背包里 ${inputType.name} 只有 ${held} 个，不够 ${wanted} 个。`);

  let furnaceBlock = findFacility(current, mcData, ['furnace']);
  if (!furnaceBlock) {
    const spare = current.inventory.items().find((entry) => entry.name === 'furnace');
    if (spare) {
      await placeBlockAt('furnace', null);
      furnaceBlock = findFacility(current, mcData, ['furnace']);
    }
    if (!furnaceBlock) throw new Error('需要熔炉：附近没有，背包里也没有 furnace 可放置（8 个圆石可 craft 一个）。');
  }
  rememberedPlaces.set('furnace', { name: 'furnace', x: furnaceBlock.position.x, y: furnaceBlock.position.y, z: furnaceBlock.position.z });

  // 燃料：煤/木炭 > 原木 > 木板。数量按产出估算并留余量。
  const fuel =
    current.inventory.items().find((entry) => entry.name === 'coal' || entry.name === 'charcoal') ||
    current.inventory.items().find((entry) => entry.name.endsWith('_log')) ||
    current.inventory.items().find((entry) => entry.name.endsWith('_planks'));
  if (!fuel) throw new Error('没有燃料：需要煤炭/木炭/木头。先 mine coal_ore 或 collect 一些原木。');
  const fuelCount = Math.min(fuel.count, Math.max(1, Math.ceil(wanted / 4)));

  const furnace = await current.openFurnace(furnaceBlock);
  try {
    await furnace.putFuel(fuel.type, null, fuelCount);
    await furnace.putInput(inputType.id, null, wanted);
    const deadline = Date.now() + 120_000;
    let output = furnace.outputItem();
    while ((!output || output.count < wanted) && Date.now() < deadline) {
      await sleep(1000);
      output = furnace.outputItem();
    }
    if (!output) throw new Error('熔炼超时仍无产物：检查原料与燃料是否正确。');
    const taken = await furnace.takeOutput();
    return { smelted: output.name, count: taken ? taken.count : output.count, fuel: fuel.name };
  } finally {
    furnace.close();
  }
}

/// 箱子操作：list 查看 / deposit 存入 / withdraw 取出。自动找附近箱子。
async function chestAction(mode, itemName, count) {
  const current = requireBot();
  const mcData = require('minecraft-data')(current.version);
  const chestBlock = findFacility(current, mcData, ['chest', 'trapped_chest', 'barrel']);
  if (!chestBlock) throw new Error('附近 6 格内没有箱子：先 place 一个 chest，或 goto 到箱子旁边。');
  rememberedPlaces.set('chest', { name: 'chest', x: chestBlock.position.x, y: chestBlock.position.y, z: chestBlock.position.z });
  const chest = await current.openChest(chestBlock);
  try {
    if (mode === 'list') {
      return { items: chest.containerItems().map((item) => ({ name: item.name, count: item.count })) };
    }
    const itemType = mcData.itemsByName[String(itemName || '')];
    if (!itemType) throw new Error(`未知物品：${itemName}（用英文 ID）。`);
    const wanted = Math.max(1, Math.min(Number(count) || 1, 64));
    if (mode === 'deposit') {
      await chest.deposit(itemType.id, null, wanted);
      return { deposited: itemType.name, count: wanted };
    }
    if (mode === 'withdraw') {
      await chest.withdraw(itemType.id, null, wanted);
      return { withdrew: itemType.name, count: wanted };
    }
    throw new Error(`未知 mode：${mode}（支持 list/deposit/withdraw）。`);
  } finally {
    chest.close();
  }
}

/// 按坐标破坏方块：自动选工具、太远先走近（建筑清障/开门窗/挖掉放错的方块）。
async function digAt(x, y, z) {
  const current = requireBot();
  const pathfinder = require('mineflayer-pathfinder');
  const feet = current.entity.position.floored();
  const targetPos = feet.offset(Math.round(Number(x)) - feet.x, Math.round(Number(y)) - feet.y, Math.round(Number(z)) - feet.z);
  const target = current.blockAt(targetPos);
  if (!target || target.name === 'air') throw new Error('目标位置没有方块（是空气）。');
  if (target.name === 'bedrock') throw new Error('基岩挖不动。');
  if (targetPos.distanceTo(feet) > 4.5) {
    await current.pathfinder.goto(new pathfinder.goals.GoalNear(targetPos.x, targetPos.y, targetPos.z, 3));
  }
  const mcData = require('minecraft-data')(current.version);
  await equipBestToolFor(current, mcData.blocksByName[target.name]);
  await current.dig(target);
  return { dug: target.name, x: targetPos.x, y: targetPos.y, z: targetPos.z };
}

/// 睡觉跳过夜晚：自动找 12 格内的床，睡到自然醒。
async function sleepInBed() {
  const current = requireBot();
  const mcData = require('minecraft-data')(current.version);
  const timeOfDay = current.time.timeOfDay;
  if (timeOfDay < 12542 || timeOfDay > 23460) {
    throw new Error('现在不是夜晚（约 12542-23460 才能睡）：白天不用睡觉。');
  }
  const bedIds = Object.values(mcData.blocksByName)
    .filter((block) => block.name.endsWith('_bed'))
    .map((block) => block.id);
  const bed = current.findBlock({ matching: bedIds, maxDistance: 12 });
  if (!bed) throw new Error('附近 12 格内没有床：craft 床（3 羊毛 + 3 木板）并 place 放下。');
  const distance = bed.position.distanceTo(current.entity.position);
  if (distance > 4) {
    const pathfinder = require('mineflayer-pathfinder');
    await current.pathfinder.goto(new pathfinder.goals.GoalNear(bed.position.x, bed.position.y, bed.position.z, 2));
  }
  await current.sleep(bed);
  // 等到天亮（或 30 秒兜底），然后起床。
  const deadline = Date.now() + 30_000;
  while (Date.now() < deadline) {
    const now = current.time.timeOfDay;
    if (now < 12542 && now < 23460) break;
    await sleep(1000);
  }
  try {
    await current.wake();
  } catch {
    /* 已醒 */
  }
  return { slept: true, time: current.time.timeOfDay };
}

/// 进食：指定食物或自动选背包里饱食度最高的。
async function eatFood(itemName) {
  const current = requireBot();
  const mcData = require('minecraft-data')(current.version);
  const needle = String(itemName || '').toLowerCase();
  let item = null;
  if (needle) {
    item = current.inventory.items().find((entry) => entry.name === needle || entry.name.includes(needle));
    if (!item) throw new Error(`背包里没有食物「${itemName}」。`);
  } else {
    item = current
      .inventory
      .items()
      .filter((entry) => mcData.foodsByName && mcData.foodsByName[entry.name])
      .sort((a, b) => (mcData.foodsByName[b.name].foodPoints || 0) - (mcData.foodsByName[a.name].foodPoints || 0))[0];
    if (!item) throw new Error('背包里没有食物：先 collect 甜浆果/打猎，或 craft 面包（3 小麦）。');
  }
  await current.equip(item, 'hand');
  await current.eat();
  return { ate: item.name, food: current.food };
}

/// 钓鱼：自动装备鱼竿、找水、抛竿等待咬钩。
async function fishOnce(timeoutSec) {
  const current = requireBot();
  const mcData = require('minecraft-data')(current.version);
  const rod = current.inventory.items().find((entry) => entry.name === 'fishing_rod');
  if (!rod) throw new Error('没有鱼竿：craft fishing_rod（3 木棍 + 2 线，线来自蜘蛛/蛛网）。');
  await current.equip(rod, 'hand');
  const water = current.findBlock({ matching: mcData.blocksByName.water.id, maxDistance: 10 });
  if (!water) throw new Error('附近 10 格内没有水：走到河边/湖边再钓。');
  await current.lookAt(water.position.offset(0.5, 0.5, 0.5));
  const seconds = Math.max(10, Math.min(Number(timeoutSec) || 60, 120));
  try {
    const caught = await Promise.race([
      current.fish(),
      sleep(seconds * 1000).then(() => {
        throw new Error('fish-timeout');
      }),
    ]);
    return { caught: caught && caught.name ? caught.name : 'unknown' };
  } catch (error) {
    if (error.message === 'fish-timeout') {
      // 收竿（取消浮漂），不报错——没钓到也是正常结果。
      try {
        current.activateItem();
      } catch {
        /* 忽略 */
      }
      return { caught: null, note: `${seconds} 秒内没有咬钩` };
    }
    throw error;
  }
}

/// 探索：随机方向走一段，返回新位置的发现（矿点/设施/实体）。
async function exploreAround(radius) {
  const current = requireBot();
  const pathfinder = require('mineflayer-pathfinder');
  const range = Math.max(8, Math.min(Number(radius) || 32, 96));
  const angle = Math.random() * Math.PI * 2;
  const feet = current.entity.position.floored();
  const targetX = feet.x + Math.round(Math.cos(angle) * range);
  const targetZ = feet.z + Math.round(Math.sin(angle) * range);
  let reached = true;
  try {
    await current.pathfinder.goto(new pathfinder.goals.GoalNear(targetX, feet.y, targetZ, 6));
  } catch {
    reached = false; // 走不到也报告半途发现
  }
  return {
    movedTo: vectorToPlain(current.entity.position),
    reachedTarget: reached,
    discovered: notableBlocks(current).slice(0, 8),
    nearbyEntities: Object.values(current.entities)
      .filter((entity) => entity !== current.entity && entity.position.distanceTo(current.entity.position) <= 24)
      .slice(0, 8)
      .map((entity) => ({ name: entity.name || entity.displayName || 'unknown', kind: entity.kind })),
  };
}

// ---------- 命令分发 ----------

const actions = {
  discover: async () => ({ rooms: await discoverRooms() }),
  connect: async (payload) => connect(payload),
  disconnect: async () => {
    if (bot) bot.quit();
    cleanupBotState();
    return { disconnected: true };
  },
  status: async () => statusView(),
  snapshot: async () => snapshot(),
  say: async (payload) => {
    requireBot().chat(String(payload.text || '').slice(0, 240));
    return { said: true };
  },
  follow: async (payload) => follow(String(payload.player || '')),
  stop: async () => stopFollow(),
  'execute-action': async (payload) => {
    const name = payload && payload.name;
    const args = (payload && payload.args) || {};
    if (name === 'goto') return gotoPosition(args.x, args.y, args.z);
    if (name === 'come') return comeToPlayer(String(args.player || ''));
    if (name === 'collect-block' || name === 'mine') return collectBlocks(String(args.block || ''), args.count);
    if (name === 'equip') return equipItem(String(args.item || ''));
    if (name === 'craft') return craftItem(String(args.item || ''), args.count);
    if (name === 'attack') return attackTarget(args.target ? String(args.target) : null);
    if (name === 'place') {
      const target =
        args.x !== undefined && args.y !== undefined && args.z !== undefined
          ? { x: Number(args.x), y: Number(args.y), z: Number(args.z) }
          : null;
      return placeBlockAt(String(args.block || ''), target);
    }
    if (name === 'give') return giveToPlayer(String(args.player || ''), String(args.item || ''), args.count);
    if (name === 'look') return lookAtTarget(args);
    if (name === 'smelt') return smeltItem(String(args.item || ''), args.count);
    if (name === 'chest') return chestAction(String(args.mode || 'list'), args.item, args.count);
    if (name === 'build') return buildStructure(args.blocks);
    if (name === 'fill') return fillVolume(args);
    if (name === 'dig') return digAt(args.x, args.y, args.z);
    if (name === 'sleep') return sleepInBed();
    if (name === 'eat') return eatFood(args.item);
    if (name === 'fish') return fishOnce(args.count);
    if (name === 'explore') return exploreAround(args.radius);
    throw new Error(`不支持的动作：${name}（支持 goto/come/mine/equip/craft/attack/place/give/look/smelt/chest/build/fill/dig/sleep/eat/fish/explore）`);
  },
  'cancel-action': async () => {
    buildCancelled = true; // 建造循环每块检查一次
    if (bot) {
      stopFollow();
      bot.pathfinder.setGoal(null);
      bot.pvp.stop();
    }
    collecting = null;
    return { cancelled: true };
  },
};

const rl = readline.createInterface({ input: process.stdin });
rl.on('line', async (line) => {
  const trimmed = line.trim();
  if (!trimmed) return;
  let command;
  try {
    command = JSON.parse(trimmed);
  } catch {
    return;
  }
  if (command.type !== 'command') return;
  const action = actions[command.action];
  if (!action) {
    respond(command.id, false, `未知 action：${command.action}`);
    return;
  }
  try {
    const data = await action(command.payload || {});
    respond(command.id, true, data);
  } catch (error) {
    // 教学式反馈：错误信息本身教会模型下一步该怎么玩（借鉴 numen 反馈回路）。
    respond(command.id, false, teach(command.action, error));
  }
});

process.on('uncaughtException', (error) => {
  log('error', `sidecar 未捕获异常，退出重建：${error.message}`);
  // 必须退出：半死进程会让 Rust 的 on_exit/退避自愈链路永不触发。
  process.exit(1);
});
process.on('unhandledRejection', (error) => {
  log('error', `sidecar 未处理拒绝，退出重建：${error && error.message ? error.message : error}`);
  process.exit(1);
});

log('info', 'minecraft sidecar 就绪');
