import type { ConnectionStatus, SourceKind } from '@/shared/types/monitor';
import { shallowReadonly, shallowRef } from 'vue';
import { getGameConnection, onGameConnectionChanged } from './ipc';

export const sourceLabels = {
  desktop: 'monitor.desktop',
  browserCloud: 'monitor.browserCloud',
} as const satisfies Record<SourceKind, string>;

const connection = shallowRef<ConnectionStatus>({ state: 'disconnected' });
export const gameConnection = shallowReadonly(connection);

export async function initGameConnection(): Promise<void> {
  // 先监听再读快照，避免查询期间的连接变化丢失或被旧快照覆盖。
  let receivedEvent = false;
  await onGameConnectionChanged((status: ConnectionStatus) => {
    receivedEvent = true;
    connection.value = status;
  });
  const initial = await getGameConnection();
  if (!receivedEvent) connection.value = initial;
}
