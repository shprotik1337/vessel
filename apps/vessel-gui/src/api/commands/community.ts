import { invokeCommand } from "../invoke";
import type {
  CommunityOverviewResponse,
  CommunityUserProfileResponse,
  CommunityUsersSearchResponse,
  RoomCurrentState,
  RoomResponse,
  TrackRef,
} from "../types";

export async function communityOverview(): Promise<CommunityOverviewResponse> {
  return invokeCommand<CommunityOverviewResponse>("community_overview");
}

export async function communityFriendsSearch(
  query: string,
): Promise<CommunityUsersSearchResponse> {
  return invokeCommand<CommunityUsersSearchResponse>("community_friends_search", { query });
}

export async function communityFriendsRequest(params: {
  username?: string;
  userId?: string;
}): Promise<string> {
  return invokeCommand<string>("community_friends_request", {
    username: params.username ?? null,
    userId: params.userId ?? null,
  });
}

export async function communityFriendsAccept(userId: string): Promise<void> {
  return invokeCommand("community_friends_accept", { userId });
}

export async function communityFriendsRemove(userId: string): Promise<void> {
  return invokeCommand("community_friends_remove", { userId });
}

export async function communityRoomCurrent(): Promise<RoomCurrentState> {
  return invokeCommand<RoomCurrentState>("community_room_current");
}

export async function communityRoomCreate(params: {
  title: string;
  maxMembers: number;
  isPrivate: boolean;
}): Promise<RoomResponse> {
  return invokeCommand<RoomResponse>("community_room_create", {
    title: params.title,
    maxMembers: params.maxMembers,
    isPrivate: params.isPrivate,
  });
}

export async function communityRoomJoin(params: {
  code?: string;
  roomId?: string;
}): Promise<RoomResponse> {
  return invokeCommand<RoomResponse>("community_room_join", {
    code: params.code ?? null,
    roomId: params.roomId ?? null,
  });
}

export async function communityRoomLeave(roomId: string): Promise<void> {
  return invokeCommand("community_room_leave", { roomId });
}

export async function communityRoomClose(roomId: string): Promise<void> {
  return invokeCommand("community_room_close", { roomId });
}

export async function communityRoomChat(roomId: string, text: string): Promise<void> {
  return invokeCommand("community_room_chat", { roomId, text });
}

export async function communityRoomSuggest(
  roomId: string,
  track: TrackRef,
  options?: { tracks?: TrackRef[]; collectionTitle?: string | null },
): Promise<void> {
  return invokeCommand("community_room_suggest", {
    roomId,
    track,
    tracks: options?.tracks && options.tracks.length > 0 ? options.tracks : undefined,
    collectionTitle: options?.collectionTitle?.trim() || undefined,
  });
}

export async function communityRoomDecideSuggestion(params: {
  roomId: string;
  suggestionId: string;
  approve: boolean;
  playImmediately?: boolean;
}): Promise<void> {
  return invokeCommand("community_room_decide_suggestion", {
    roomId: params.roomId,
    suggestionId: params.suggestionId,
    approve: params.approve,
    playImmediately: params.playImmediately ?? false,
  });
}

export async function communityRoomKick(roomId: string, userId: string): Promise<RoomResponse> {
  return invokeCommand<RoomResponse>("community_room_kick", { roomId, userId });
}

export async function communityRoomTransfer(
  roomId: string,
  userId: string,
): Promise<RoomResponse> {
  return invokeCommand<RoomResponse>("community_room_transfer", { roomId, userId });
}

export async function communityRoomSetRole(
  roomId: string,
  userId: string,
  role: "co_host" | "guest",
): Promise<RoomResponse> {
  return invokeCommand<RoomResponse>("community_room_set_role", { roomId, userId, role });
}

export async function communityRoomUpdateSettings(params: {
  roomId: string;
  title?: string;
  maxMembers?: number;
  isPrivate?: boolean;
}): Promise<RoomResponse> {
  return invokeCommand<RoomResponse>("community_room_update_settings", {
    roomId: params.roomId,
    title: params.title ?? null,
    maxMembers: params.maxMembers ?? null,
    isPrivate: params.isPrivate ?? null,
  });
}

export async function communityUserProfile(
  userId: string,
  period?: "week" | "month" | "all",
): Promise<CommunityUserProfileResponse> {
  return invokeCommand<CommunityUserProfileResponse>("community_user_profile", {
    userId,
    period: period ?? null,
  });
}
