<script setup lang="ts">
import WorkspaceCard from '@/components/layout/WorkspaceCard.vue';
import GameSourceGroup from '@/components/monitor/GameSourceGroup.vue';
import { automationStatus } from '@/features/automation/state';
import {
  type SourceItem,
  gameSources,
  selectedSource,
  sourceGroups,
} from '@/features/monitor/connection';
import { resizeGameSource720p } from '@/features/monitor/ipc';
import { usePreview } from '@/features/monitor/preview';
import { formatBackendError, isUnsupportedResolution } from '@/shared/errors';
import { useAppI18n } from '@/shared/i18n';
import { useTranslatedToast } from '@/shared/i18n/toast';
import type { ScreenshotFormat } from '@/shared/types/monitor';
import { computed, ref, watch, onWatcherCleanup } from 'vue';

const { t } = useAppI18n();
const toast = useTranslatedToast();

const formatOptions: { label: string; value: ScreenshotFormat }[] = [
  { label: 'JPEG', value: 'jpeg' },
  { label: 'PNG', value: 'png' },
  { label: 'WebP', value: 'webp' },
];
const fpsOptions = [0.5, 1, 2, 5, 10, 30].map(
  (value: number): { label: string; value: number } => ({ label: `${value} FPS`, value }),
);

const busy = computed((): boolean => automationStatus.value.state !== 'idle');
const hovered = ref<number | null>(null);
const temporaryId = ref<number | null>(null);
const candidate = computed((): number | null =>
  busy.value
    ? null
    : (gameSources.value.find((s: SourceItem): boolean => s.id === hovered.value)?.id ?? null),
);
watch(candidate, (id: number | null) => {
  temporaryId.value = null;
  if (id === null) return;
  const timer = setTimeout(() => {
    temporaryId.value = id;
  }, 200);
  onWatcherCleanup(() => clearTimeout(timer));
});
watch(busy, () => {
  hovered.value = null;
});
const previewSource = computed(
  (): SourceItem | undefined =>
    gameSources.value.find((s: SourceItem): boolean => s.id === temporaryId.value) ??
    selectedSource.value,
);
const previewId = computed((): number | null => previewSource.value?.id ?? null);
const { fps, format, running, imageUrl, error } = usePreview(previewId);
const previewAction = computed((): string => t(running.value ? 'monitor.pause' : 'monitor.resume'));
const resizing = ref(false);
const canResizeCloud = computed(
  (): boolean =>
    previewSource.value?.kind === 'browserCloud' && isUnsupportedResolution(error.value),
);
const emptyMessage = computed((): string => {
  if (error.value) return formatBackendError(error.value);
  if (previewSource.value) return t(running.value ? 'monitor.empty' : 'monitor.previewPaused');
  return t(gameSources.value.length ? 'monitor.choose' : 'monitor.noGame');
});
async function resizeCloud(): Promise<void> {
  const source = previewSource.value;
  if (!source || busy.value || resizing.value) return;
  resizing.value = true;
  try {
    await resizeGameSource720p(source.id);
  } catch {
    toast.add({ color: 'error' }, () => ({ title: t('monitor.resizeFailed') }));
  } finally {
    resizing.value = false;
  }
}
</script>
<template>
  <div class="grid h-full grid-cols-[minmax(14rem,32%)_minmax(0,1fr)] gap-3">
    <WorkspaceCard header-class="flex h-14 items-center">
      <template #header
        ><h1 class="text-lg font-semibold">{{ t('monitor.sources') }}</h1></template
      >
      <div class="flex flex-col gap-5">
        <GameSourceGroup
          v-for="group in sourceGroups"
          :key="group.kind"
          :busy="busy"
          class="not-first:border-t not-first:border-default not-first:pt-4"
          :group="group"
          @hover="hovered = $event"
        />
      </div>
    </WorkspaceCard>
    <WorkspaceCard header-class="flex h-14 items-center">
      <template #header
        ><h2 class="text-lg font-semibold">{{ t('monitor.preview') }}</h2></template
      >
      <div class="flex min-h-full items-center">
        <div class="mx-auto w-full max-w-3xl min-w-0">
          <div
            class="relative grid aspect-video place-items-center overflow-hidden rounded-xl border border-default bg-elevated/50"
          >
            <img
              v-if="imageUrl"
              :alt="t('monitor.imageAlt')"
              class="absolute size-full object-contain"
              :src="imageUrl"
            />
            <div
              v-else
              class="flex flex-col items-center gap-3 px-3 text-center text-sm text-muted"
              role="status"
            >
              <UIcon
                class="size-8 text-dimmed"
                :name="
                  error
                    ? 'i-lucide-image-off'
                    : gameSources.length
                      ? 'i-lucide-mouse-pointer-click'
                      : 'i-lucide-monitor-off'
                "
              />
              <strong v-if="error && previewSource?.selected" class="font-medium text-toned">{{
                previewSource.label
              }}</strong>
              {{ emptyMessage }}
              <div v-if="error" class="flex flex-wrap items-center justify-center gap-2">
                <UButton
                  color="neutral"
                  icon="i-lucide-file-text"
                  :label="t('common.viewLogs')"
                  to="/log"
                  variant="link"
                />
                <UButton
                  v-if="canResizeCloud"
                  color="neutral"
                  :disabled="busy || resizing"
                  icon="i-lucide-monitor-check"
                  :label="t('monitor.set720p')"
                  variant="link"
                  @click="resizeCloud"
                />
              </div>
            </div>
            <UBadge
              v-if="previewSource && !previewSource.selected"
              class="absolute top-3 right-3"
              color="neutral"
              >{{ t('monitor.temporary', { name: previewSource.label }) }}</UBadge
            >
            <UBadge
              v-else-if="!running && imageUrl"
              class="absolute top-3 right-3"
              color="neutral"
              >{{ t('monitor.previewPaused') }}</UBadge
            >
          </div>
          <div v-if="previewSource" class="mt-2 flex min-h-8 flex-wrap items-center gap-1 text-sm">
            <UTooltip :text="previewSource.title"
              ><span class="min-w-0 flex-1 truncate text-muted">{{
                previewSource.title
              }}</span></UTooltip
            >
            <UTooltip :text="previewAction">
              <UButton
                :aria-label="previewAction"
                color="neutral"
                :icon="running ? 'i-lucide-pause' : 'i-lucide-play'"
                size="sm"
                variant="ghost"
                @click="running = !running"
              />
            </UTooltip>
            <div class="ml-auto flex gap-1">
              <USelect
                v-model="fps"
                :aria-label="t('monitor.frameRate')"
                :items="fpsOptions"
                size="sm"
                variant="ghost"
              />
              <USelect
                v-model="format"
                :aria-label="t('monitor.format')"
                :items="formatOptions"
                size="sm"
                variant="ghost"
              />
            </div>
          </div>
        </div>
      </div>
    </WorkspaceCard>
  </div>
</template>
