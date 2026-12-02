import type { ConnectionStatus } from '@/shared/types/monitor';
import { isTauri } from '@tauri-apps/api/core';
import { useIntervalFn } from '@vueuse/core';
import { shallowReadonly, shallowRef } from 'vue';
import { getGameConnection } from './ipc';

const connection = shallowRef<ConnectionStatus>({ state: 'disconnected' });

export const gameConnection = shallowReadonly(connection);

/** 读取后端连接投影。截图的成功或失败由预览页面独立处理。 */
export function useGameConnectionPolling(): void {
  if (!isTauri()) return;
  let refreshing = false;
  useIntervalFn(
    async (): Promise<void> => {
      if (refreshing) return;
      refreshing = true;
      try {
        connection.value = await getGameConnection();
      } catch {
        // IPC 可能在应用初始化期间尚不可用。保留最近一次成功的投影。
      } finally {
        refreshing = false;
      }
    },
    500,
    { immediateCallback: true },
  );
}
