export const aronaAvatar = {
  id: "arona-4-6",
  displayName: "阿洛娜 4.6",
  modelUrl: "/live2d/arona/model.model3.json",
  parameters: {
    angleX: "ParamAngleX",
    angleY: "ParamAngleY",
    angleZ: "Param7",
    bodyAngleX: "ParamBodyAngleX",
    bodyAngleY: "ParamBodyAngleY",
    eyeLeftOpen: "ParamEyeLOpen",
    eyeRightOpen: "ParamEyeROpen",
    mouthOpen: "ParamMouthOpenY",
    breath: "ParamBreath",
    mouseTrackX: "Param58",
    mouseTrackY: "Param59",
  },
  motions: {
    idle: "Idle",
    snack: "Snack",
  },
  expressions: {
    neutral: "neutral",
    blush: "blush",
    starEyes: "star-eyes",
    angry: "angry",
    sleepy: "sleepy",
    gloomy: "gloomy",
    wink: "wink",
    drool: "drool",
    dizzy: "dizzy",
    spiral: "spiral",
    mouthMorph: "mouth-morph",
    mouthMorph2: "mouth-morph-2",
    fingerprintLock: "fingerprint-lock",
  },
} as const;

export type AronaExpression = keyof typeof aronaAvatar.expressions;

// 表情参数直写表：SDK 的 expression() 在本模型上效果不持久（表情动作出队后即被
// loadParam 擦除），改为在 beforeModelUpdate 中每帧直写这些参数（与眨眼/视线同一
// 机制，已被验证可靠）。取值来自 expressions/*.exp3.json，参数值为 0 的辅助项省略
// （等效基线，无副作用）。牛奶/墨镜/哭哭/抓抓/猫猫的表情文件是给新版模型做的，
// 当前 moc3 实测写入后无任何视觉效果（参数不存在或不控制显示），不纳入。
export const aronaExpressionParams: Record<Exclude<AronaExpression, "neutral">, ReadonlyArray<readonly [string, number]>> = {
  blush: [["ParamCheek", 1]],
  starEyes: [["Param9", 30]],
  angry: [["Param14", 30]],
  sleepy: [["Param20", 30]],
  gloomy: [["Param15", 30]],
  wink: [["Param11", 30]],
  drool: [["Param19", 30]],
  dizzy: [["Param13", 30]],
  spiral: [["Param12", 30]],
  mouthMorph: [["Param10", -30]],
  mouthMorph2: [["Param10", 30]],
  fingerprintLock: [["Param16", 30]],
};
