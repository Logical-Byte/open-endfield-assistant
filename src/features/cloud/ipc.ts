//! Tauri 后端接口封装：受管云终末地的状态查询与启动。

import type { CloudStatus } from '@/shared/types/cloud';
import { invoke } from '@tauri-apps/api/core';

/** 查询受管云终末地是否正在运行、是否已经开始串流。不会启动浏览器。 */
export async function getCloudStatus(): Promise<CloudStatus> {
  return await invoke<CloudStatus>('cloud_status');
}

/** 启动或复用受管云终末地浏览器，并尝试让它进入可以开始任务的状态。 */
export async function openCloudGame(): Promise<CloudStatus> {
  return await invoke<CloudStatus>('open_cloud_game');
}
