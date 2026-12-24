//! Tauri 后端接口封装：类型安全地调用 Rust 命令、监听后端事件。

import type { ConnectionStatus, ScreenshotFormat } from '@/shared/types/monitor';
import { listen, type Event } from '@tauri-apps/api/event';
import { invoke } from '@tauri-apps/api/core';

/**
 * 截取游戏窗口画面：按指定尺寸缩放并编码为指定格式，返回 base64 图片数据
 * （不含 data URL 前缀，调用方自行拼接）。帧率控制等轮询逻辑由前端负责。
 */
export async function screenshot(
  id: number,
  width: number,
  height: number,
  format: ScreenshotFormat,
): Promise<string> {
  return await invoke<string>('screenshot', { id, width, height, format });
}

export async function getGameConnection(): Promise<ConnectionStatus> {
  return invoke<ConnectionStatus>('get_game_connection');
}

export async function onGameConnectionChanged(
  callback: (status: ConnectionStatus) => void,
): Promise<() => void> {
  return listen<ConnectionStatus>('game-connection-changed', (event: Event<ConnectionStatus>) =>
    callback(event.payload),
  );
}

export function selectGameSource(id: number): Promise<ConnectionStatus> {
  return invoke<ConnectionStatus>('select_game_source', { id });
}

/** 按用户请求把指定游戏来源调整为 1280×720。 */
export async function resizeGameSource720p(id: number): Promise<void> {
  await invoke('resize_game_source_720p', { id });
}
