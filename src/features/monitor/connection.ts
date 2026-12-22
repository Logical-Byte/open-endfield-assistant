import { t } from '@/shared/i18n';
import type { ConnectionStatus, GameSource, SourceKind } from '@/shared/types/monitor';
import { computed, shallowRef } from 'vue';
import { getGameConnection, onGameConnectionChanged, selectGameSource } from './ipc';

const connection = shallowRef<ConnectionStatus>({ sources: [], selected: null, revision: 0 });
export type SourceItem = GameSource & { label: string; windowLabel: string; selected: boolean };
const categories = {
  desktop: { name: 'monitor.desktop', icon: 'i-lucide-monitor', help: 'monitor.launch' },
  browserCloud: { name: 'monitor.browserCloud', icon: 'i-lucide-cloud', help: 'monitor.browser' },
} as const satisfies Record<SourceKind, { name: string; icon: string; help: string }>;
export interface SourceGroup {
  kind: SourceKind;
  name: string;
  icon: string;
  help: string;
  sources: SourceItem[];
}
export const sourceGroups = computed((): SourceGroup[] =>
  (Object.keys(categories) as SourceKind[]).map((kind: SourceKind): SourceGroup => {
    const category = categories[kind];
    const name = t(category.name);
    const windows = connection.value.sources.filter(
      (source: GameSource): boolean => source.kind === kind,
    );
    return {
      kind,
      name,
      icon: category.icon,
      help: t(category.help),
      sources: windows.map((source: GameSource, i: number): SourceItem => ({
        ...source,
        selected: source.id === connection.value.selected,
        label: windows.length > 1 ? t('monitor.numbered', { name, number: i + 1 }) : name,
        windowLabel:
          windows.length > 1 ? t('monitor.windowNumber', { number: i + 1 }) : t('monitor.window'),
      })),
    };
  }),
);
export const gameSources = computed((): SourceItem[] =>
  sourceGroups.value.flatMap((group: SourceGroup): SourceItem[] => group.sources),
);
export const selectedSource = computed((): SourceItem | undefined =>
  gameSources.value.find((source: SourceItem): boolean => source.selected),
);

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
