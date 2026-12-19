import { expect, it, vi } from 'vitest';
import type { ConnectionStatus } from '@/shared/types/monitor';
import { gameConnection, initGameConnection } from './connection';

let notify: (status: ConnectionStatus) => void;
vi.mock('./ipc', () => ({
  onGameConnectionChanged: async (callback: typeof notify) => {
    notify = callback;
  },
  getGameConnection: async (): Promise<ConnectionStatus> => {
    notify({ state: 'connected', title: 'Endfield', sourceKind: 'desktop' });
    return { state: 'disconnected' };
  },
}));

it('初始化期间收到的连接事件优先于迟到的快照，随后断开也会更新', async () => {
  await initGameConnection();
  expect(gameConnection.value.state).toBe('connected');
  notify({ state: 'disconnected' });
  expect(gameConnection.value.state).toBe('disconnected');
});
