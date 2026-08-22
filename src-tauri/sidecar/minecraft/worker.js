/**
 * you_ai Minecraft 化身 sidecar（mineflayer）。
 *
 * stdio JSONL 协议（每行一条 JSON）：
 *   入：{ type: 'command', id, action, payload }
 *   出：{ type: 'response', id, ok, data|error } | { type: 'event', event }
 *
 * action：discover / connect / disconnect / status / snapshot / say /
 *         follow / stop / execute-action(goto|come|collect-block) / cancel-action
 * event：chat / players / disconnected / death / log / oxygen-danger / food-shortage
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
  bot.loadPlugin(pathfinder.pathfinder);
  bot.loadPlugin(collectBlock.plugin);
  bot.loadPlugin(pvp.plugin);
  bot.loadPlugin(autoEat.plugin || autoEat);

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
    emitEvent({ kind: 'death', position });
  });
  bot.on('health', () => {
    if (bot && bot.food <= 6) emitEvent({ kind: 'food-shortage', food: bot.food });
  });
  bot.on('end', (reason) => {
    emitEvent({ kind: 'disconnected', reason: String(reason || '连接关闭') });
    cleanupBotState();
  });
  bot.on('error', (error) => {
    emitEvent({ kind: 'disconnected', reason: String(error && error.message ? error.message : error) });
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
  return {
    position: vectorToPlain(position),
    health: current.health,
    food: current.food,
    oxygen: current.oxygenLevel,
    time: current.time.timeOfDay,
    inventory,
    nearbyEntities: entities,
    players: playerList(),
  };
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

async function collectBlocks(blockName, count) {
  const current = requireBot();
  const requested = Math.max(1, Math.min(Number(count) || 1, 64));
  collecting = { block: blockName, requested, collected: 0 };
  try {
    const mcData = require('minecraft-data')(current.version);
    const blockType = mcData.blocksByName[blockName];
    if (!blockType) throw new Error(`未知方块：${blockName}`);
    let remaining = requested;
    while (remaining > 0) {
      const found = current.findBlocks({
        matching: (block) => block.type === blockType.id,
        maxDistance: 64,
        count: Math.min(remaining, 16),
      });
      if (found.length === 0) break;
      const targets = found.map((position) => current.blockAt(position));
      await current.collectBlock.collect(targets);
      const got = targets.length;
      collecting.collected += got;
      remaining -= got;
      emitEvent({ kind: 'log', level: 'info', message: `采集进度 ${collecting.collected}/${requested}（${blockName}）` });
    }
    return { block: blockName, requested, collected: collecting.collected, complete: remaining <= 0 };
  } finally {
    collecting = null;
  }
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
    if (name === 'collect-block') return collectBlocks(String(args.block || ''), args.count);
    throw new Error(`不支持的动作：${name}（支持 goto/come/collect-block）`);
  },
  'cancel-action': async () => {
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
    respond(command.id, false, error && error.message ? error.message : String(error));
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
