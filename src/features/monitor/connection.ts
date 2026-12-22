import { t } from '@/shared/i18n';
import type { ConnectionStatus, SourceKind } from '@/shared/types/monitor';
import { computed, shallowRef } from 'vue';
import { getGameConnection, onGameConnectionChanged, selectGameSource } from './ipc';

const connection = shallowRef<ConnectionStatus>({ sources: [], selected: null, revision: 0 });
const kinds: SourceKind[] = ['desktop', 'browserCloud'];
export const sourceGroups = computed(() =>
  kinds.map((kind) => {
    const name = t(kind === 'desktop' ? 'monitor.desktop' : 'monitor.browserCloud');
    const windows = connection.value.sources.filter((source) => source.kind === kind);
    return {
      kind,
      name,
      sources: windows.map((source, i) => ({
        ...source,
        selected: source.id === connection.value.selected,
        label: windows.length > 1 ? t('monitor.numbered', { name, number: i + 1 }) : name,
        windowLabel:
          windows.length > 1 ? t('monitor.windowNumber', { number: i + 1 }) : t('monitor.window'),
      })),
    };
  }),
);
export const gameSources = computed(() => sourceGroups.value.flatMap((group) => group.sources));
export const selectedSource = computed(() => gameSources.value.find((source) => source.selected));

// 后台事件、初始化读取和点击选择的响应可能乱序到达。
function apply(status: ConnectionStatus) {
  if (status.revision >= connection.value.revision) connection.value = status;
}
export async function selectSource(id: number): Promise<void> {
  apply(await selectGameSource(id));
}
export async function initGameConnection(): Promise<void> {
  await onGameConnectionChanged(apply);
  apply(await getGameConnection());
}
export type SourceGroup = (typeof sourceGroups.value)[number];
