import { expect, it, vi } from 'vitest';
import type { ConnectionStatus } from '@/shared/types/monitor';
import { initGameConnection, selectedSource, selectSource, sourceGroups } from './connection';

let notify: (status: ConnectionStatus) => void;
const sources: ConnectionStatus['sources'] = [
  { id: 5, kind: 'desktop', title: 'Endfield' },
  { id: 7, kind: 'desktop', title: 'Endfield' },
];
vi.mock('./ipc', () => ({
  onGameConnectionChanged: async (callback: typeof notify) => {
    notify = callback;
  },
  getGameConnection: async () => {
    notify({ revision: 2, sources, selected: null });
    return { revision: 1, sources: [], selected: null };
  },
  selectGameSource: async (id: number) => ({ revision: 4, sources, selected: id }),
}));
it('迟到的读取和后台事件不能覆盖新选择，重新编号不改变目标', async () => {
  await initGameConnection();
  expect(sourceGroups.value[0]?.sources).toHaveLength(2);
  expect(selectedSource.value).toBeUndefined();
  await selectSource(7);
  notify({ revision: 3, sources, selected: 5 });
  expect(selectedSource.value?.id).toBe(7);
  expect(selectedSource.value?.label).toContain('2');
  notify({ revision: 5, sources: sources.slice(1), selected: 7 });
  expect(selectedSource.value?.id).toBe(7);
  expect(selectedSource.value?.label).not.toContain('2');
  notify({ revision: 6, sources: [], selected: null });
  expect(selectedSource.value).toBeUndefined();
});
