import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import type { Plugin } from "vite";

const host = process.env.TAURI_DEV_HOST;
const projectRoot = path.dirname(fileURLToPath(import.meta.url));
const avatarRoot = path.join(projectRoot, "assets", "live2d", "arona-4-6");
const avatarSourcePath = path.join(avatarRoot, "阿洛娜4.6");
const avatarOutputPath = "live2d/arona";
const cubismCorePath = path.join(
  projectRoot,
  "node_modules",
  "@hazart-pkg",
  "live2d-core",
  "live2dcubismcore.min.js",
);

function live2dAssets(): Plugin {
  const avatarFiles = new Map<string, Buffer>([
    ["expressions/neutral.exp3.json", Buffer.from('{"Type":"Live2D Expression","Parameters":[]}')],
    ["model.moc3", readAvatarFile("阿洛娜4_backup2025_0815_2142_backup2025_1017_2227.moc3")],
    ["physics.physics3.json", readAvatarFile("阿洛娜4_backup2025_0815_2142_backup2025_1017_2227.physics3.json")],
    ["display.cdi3.json", readAvatarFile("阿洛娜4_backup2025_0815_2142_backup2025_1017_2227.cdi3.json")],
    ["textures/texture_00.png", readAvatarFile("阿洛娜4_backup2025_0815_2142_backup2025_1017_2227.8192/texture_00.png")],
    ["textures/texture_01.png", readAvatarFile("阿洛娜4_backup2025_0815_2142_backup2025_1017_2227.8192/texture_01.png")],
    ["motions/idle.motion3.json", readAvatarFile("idle.motion3.json")],
    ["motions/snack.motion3.json", readAvatarFile("水饺.motion3.json")],
    ["expressions/blush.exp3.json", readAvatarFile("expressions/脸红.exp3.json")],
    ["expressions/star-eyes.exp3.json", readAvatarFile("expressions/星星眼.exp3.json")],
    ["expressions/angry.exp3.json", readAvatarFile("expressions/生气.exp3.json")],
    ["expressions/sleepy.exp3.json", readAvatarFile("expressions/眯眼.exp3.json")],
    ["expressions/gloomy.exp3.json", readAvatarFile("expressions/阴脸.exp3.json")],
    ["expressions/wink.exp3.json", readAvatarFile("expressions/挤眼.exp3.json")],
    ["expressions/drool.exp3.json", readAvatarFile("expressions/流口水.exp3.json")],
    ["expressions/dizzy.exp3.json", readAvatarFile("expressions/圈圈.exp3.json")],
    ["expressions/spiral.exp3.json", readAvatarFile("expressions/螺旋.exp3.json")],
    ["expressions/mouth-morph.exp3.json", readAvatarFile("expressions/嘴变形.exp3.json")],
    ["expressions/mouth-morph-2.exp3.json", readAvatarFile("expressions/嘴变形2.exp3.json")],
    ["expressions/fingerprint-lock.exp3.json", readAvatarFile("expressions/指纹锁.exp3.json")],
    // 牛奶(Param41 实测无视觉效果)/墨镜(Param60)/哭哭(Param48)/抓抓(Param45)/猫猫(Param24)
    // 在当前 moc3 上不可用（参数不存在或不控制显示），不注册。
  ]);
  avatarFiles.set("model.model3.json", createRuntimeModelSettings());

  function readAvatarFile(relativePath: string): Buffer {
    return fs.readFileSync(path.join(avatarSourcePath, relativePath));
  }

  function createRuntimeModelSettings(): Buffer {
    const settings = JSON.parse(
      readAvatarFile("阿洛娜4_backup2025_0815_2142_backup2025_1017_2227.model3.json").toString("utf8"),
    );

    settings.FileReferences = {
      Moc: "model.moc3",
      Textures: ["textures/texture_00.png", "textures/texture_01.png"],
      Physics: "physics.physics3.json",
      DisplayInfo: "display.cdi3.json",
      Expressions: [
        { Name: "neutral", File: "expressions/neutral.exp3.json" },
        { Name: "blush", File: "expressions/blush.exp3.json" },
        { Name: "star-eyes", File: "expressions/star-eyes.exp3.json" },
        { Name: "angry", File: "expressions/angry.exp3.json" },
        { Name: "sleepy", File: "expressions/sleepy.exp3.json" },
        { Name: "gloomy", File: "expressions/gloomy.exp3.json" },
        { Name: "wink", File: "expressions/wink.exp3.json" },
        { Name: "drool", File: "expressions/drool.exp3.json" },
        { Name: "dizzy", File: "expressions/dizzy.exp3.json" },
        { Name: "spiral", File: "expressions/spiral.exp3.json" },
        { Name: "mouth-morph", File: "expressions/mouth-morph.exp3.json" },
        { Name: "mouth-morph-2", File: "expressions/mouth-morph-2.exp3.json" },
        { Name: "fingerprint-lock", File: "expressions/fingerprint-lock.exp3.json" },
      ],
      Motions: {
        Idle: [{ File: "motions/idle.motion3.json" }],
        Snack: [{ File: "motions/snack.motion3.json" }],
      },
    };
    settings.Groups = [
      { Target: "Parameter", Name: "EyeBlink", Ids: ["ParamEyeLOpen", "ParamEyeROpen"] },
      { Target: "Parameter", Name: "LipSync", Ids: ["ParamMouthOpenY"] },
    ];

    return Buffer.from(JSON.stringify(settings));
  }

  const serveFile = (
    filePath: string,
    response: {
      statusCode?: number;
      setHeader: (name: string, value: string) => void;
      end: (body: Buffer) => void;
    },
  ) => {
    if (!fs.existsSync(filePath)) {
      response.statusCode = 404;
      response.end(Buffer.from("Not found"));
      return;
    }

    response.statusCode = 200;
    response.setHeader("Cache-Control", "no-cache");
    response.end(fs.readFileSync(filePath));
  };

  return {
    name: "you-ai-live2d-assets",
    configureServer(server) {
      server.middlewares.use((request, response, next) => {
        const requestPath = request.url?.split("?")[0];
        if (requestPath === "/vendor/live2dcubismcore.min.js") {
          response.setHeader(
            "Content-Type",
            "application/javascript; charset=utf-8",
          );
          serveFile(cubismCorePath, response);
          return;
        }

        const prefix = "/live2d/arona/";
        if (!requestPath?.startsWith(prefix)) {
          next();
          return;
        }

        const relativePath = decodeURIComponent(requestPath.slice(prefix.length));
        const asset = avatarFiles.get(relativePath);
        if (!asset) {
          response.statusCode = 400;
          response.end(Buffer.from("Unknown Live2D asset"));
          return;
        }

        response.setHeader(
          "Content-Type",
          relativePath.endsWith(".json")
            ? "application/json"
            : relativePath.endsWith(".png")
              ? "image/png"
              : "application/octet-stream",
        );
        response.statusCode = 200;
        response.setHeader("Cache-Control", "no-cache");
        response.end(asset);
      });
    },
    generateBundle() {
      if (!fs.existsSync(avatarRoot)) {
        this.error("Live2D model assets are missing: " + avatarRoot);
      }
      if (!fs.existsSync(cubismCorePath)) {
        this.error("Cubism Core runtime is missing: " + cubismCorePath);
      }

      for (const [relativePath, source] of avatarFiles) {
        this.emitFile({
          type: "asset",
          fileName: avatarOutputPath + "/" + relativePath,
          source,
        });
      }
      this.emitFile({
        type: "asset",
        fileName: "vendor/live2dcubismcore.min.js",
        source: fs.readFileSync(cubismCorePath),
      });
    },
  };
}

export default defineConfig(async () => ({
  plugins: [react(), live2dAssets()],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: host || false,
    hmr: host
      ? {
          protocol: "ws",
          host,
          port: 1421,
        }
      : undefined,
    watch: {
      ignored: ["**/src-tauri/**"],
    },
  },
}));
