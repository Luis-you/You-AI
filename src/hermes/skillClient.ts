import { invoke } from "@tauri-apps/api/core";

// 本地 Skills 技能系统客户端。

export type SkillPackage = {
  name: string;
  description: string;
  version: string;
  enabled: boolean;
  body: string;
};

export async function listSkills(): Promise<SkillPackage[]> {
  return invoke<SkillPackage[]>("skill_list");
}

export async function setSkillEnabled(name: string, enabled: boolean): Promise<SkillPackage[]> {
  return invoke<SkillPackage[]>("skill_set_enabled", { name, enabled });
}

export async function importSkill(source: string): Promise<SkillPackage[]> {
  return invoke<SkillPackage[]>("skill_import", { source });
}

export async function deleteSkill(name: string): Promise<SkillPackage[]> {
  return invoke<SkillPackage[]>("skill_delete", { name });
}

export async function chooseSkillFolder(): Promise<string | null> {
  return invoke<string | null>("skill_choose_folder");
}
