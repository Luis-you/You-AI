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
  },
} as const;

export type AronaExpression = keyof typeof aronaAvatar.expressions;
