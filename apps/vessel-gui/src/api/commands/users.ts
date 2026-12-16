import { invokeCommand } from "../invoke";
import type { UserProfile } from "../types";

export async function getUserProfile(): Promise<UserProfile | null> {
  return invokeCommand<UserProfile | null>("get_user_profile");
}

export async function getKnownUsers(): Promise<UserProfile[]> {
  return invokeCommand<UserProfile[]>("get_known_users");
}

export async function switchUser(name: string): Promise<void> {
  return invokeCommand("switch_user", { name });
}

export async function createUser(name: string): Promise<UserProfile> {
  return invokeCommand<UserProfile>("create_user", { name });
}

export async function backupUser(): Promise<string> {
  return invokeCommand<string>("backup_user");
}

export async function selectUser(name: string, remember: boolean): Promise<void> {
  return invokeCommand("select_user", { name, remember });
}

export async function clearAutoLogin(): Promise<void> {
  return invokeCommand("clear_auto_login");
}

export async function getAutoLogin(): Promise<string | null> {
  return invokeCommand<string | null>("get_auto_login");
}

export async function deleteUser(name: string): Promise<void> {
  return invokeCommand("delete_user", { name });
}

export async function getUsersDir(): Promise<string> {
  return invokeCommand<string>("get_users_dir");
}
