<script setup lang="ts">
import WorkspaceCard from '@/components/layout/WorkspaceCard.vue';
import { gameConnection } from '@/features/monitor/connection';
import { screenshot } from '@/features/monitor/ipc';
import { previewFrameUrl } from '@/features/monitor/preview';
import { formatBackendError, normalizeBackendError, type ErrorFacts } from '@/shared/errors';
import { useAppI18n } from '@/shared/i18n';
import type { ConnectionStatus, ScreenshotFormat } from '@/shared/types/monitor';
import { useIntervalFn } from '@vueuse/core';
import { computed, ref, watch } from 'vue';

const { t } = useAppI18n();

const SCREENSHOT_WIDTH = 1280;
const SCREENSHOT_HEIGHT = 720;
const formatOptions: { label: string; value: ScreenshotFormat }[] = [
  { label: 'JPEG', value: 'jpeg' },
  { label: 'PNG', value: 'png' },
  { label: 'WebP', value: 'webp' },
];
const fpsOptions = [0.5, 1, 2, 5, 10, 30].map(
  (value: number): { label: string; value: number } => ({ label: `${value} FPS`, value }),
);

const fps = ref(1);
const format = ref<ScreenshotFormat>('jpeg');
const running = ref(true);
const imageUrl = ref<string | null>(null);
const error = ref<ErrorFacts | null>(null);
type ConnectedSource = Extract<ConnectionStatus, { state: 'connected' }>;
const source = computed((): ConnectedSource | null => {
  const connection = gameConnection.value;
  return connection.state === 'connected' ? connection : null;
});
const revision = computed((): number | undefined => source.value?.revision);
const previewAction = computed((): string => t(running.value ? 'monitor.pause' : 'monitor.resume'));
const errorSummary = computed((): string | null =>
  error.value ? formatBackendError(error.value) : null,
);

let capturing = false;

async function captureOnce(): Promise<void> {
  const requestedRevision = revision.value;
  if (!running.value || requestedRevision === undefined || capturing) return;

  capturing = true;
  const requestedFormat = format.value;
  try {
    const frame = await screenshot(SCREENSHOT_WIDTH, SCREENSHOT_HEIGHT, requestedFormat);
    if (!running.value || revision.value !== requestedRevision) return;
    const url = previewFrameUrl(gameConnection.value, frame, requestedFormat);
    if (url) {
      imageUrl.value = url;
      error.value = null;
    }
  } catch (reason: unknown) {
    if (!running.value || revision.value !== requestedRevision) return;
    imageUrl.value = null;
    error.value = normalizeBackendError(reason, { operation: 'screenshot' });
  } finally {
    capturing = false;
  }
}

const { pause, resume } = useIntervalFn(
  captureOnce,
  computed((): number => Math.round(1000 / fps.value)),
  { immediate: false, immediateCallback: true },
);

watch(
  revision,
  () => {
    imageUrl.value = null;
    error.value = null;
  },
  { flush: 'sync' },
);

watch(
  [running, revision],
  ([enabled, current]: [boolean, number | undefined]) => {
    if (enabled && current !== undefined) resume();
    else pause();
  },
  { immediate: true },
);

watch(format, () => void captureOnce());
</script>

<template>
  <WorkspaceCard header-class="flex h-14 items-center">
    <template #header>
      <h1 class="text-lg font-semibold">{{ t('monitor.title') }}</h1>
    </template>

    <div class="flex min-h-full items-center justify-center px-3 pt-6 pb-12 sm:px-6">
      <div class="w-full max-w-lg">
        <h2 class="text-xl leading-tight font-semibold wrap-anywhere">
          {{ source?.title ?? t('monitor.disconnected') }}
        </h2>
        <div
          v-if="source"
          class="mt-2 flex flex-wrap items-center gap-x-3 gap-y-1 text-sm text-muted"
        >
          <span>{{
            t(source.sourceKind === 'desktop' ? 'monitor.desktop' : 'monitor.browserCloud')
          }}</span>
          <span class="inline-flex items-center gap-1.5">
            <span aria-hidden="true" class="size-1.5 rounded-full bg-success" />
            {{ t('monitor.detected') }}
          </span>
        </div>
        <p v-else class="mt-2 text-sm text-muted">{{ t('monitor.connectionHint') }}</p>

        <section v-if="source" aria-labelledby="preview-title" class="mt-6">
          <h3 id="preview-title" class="mb-2 text-sm font-medium">
            {{ t(running ? 'monitor.preview' : 'monitor.previewPaused') }}
          </h3>
          <div class="overflow-hidden rounded-xl border border-default bg-elevated/50">
            <img
              v-if="imageUrl"
              :alt="t('monitor.imageAlt')"
              class="block aspect-video w-full object-contain"
              :src="imageUrl"
            />
            <div
              v-else
              class="grid aspect-video place-content-center gap-2 p-4 text-center text-sm text-muted"
              role="status"
            >
              <span>{{ errorSummary ?? t('monitor.empty') }}</span>
              <UButton
                v-if="errorSummary"
                class="justify-self-center"
                color="neutral"
                icon="i-lucide-file-text"
                :label="t('common.viewLogs')"
                to="/log"
                variant="link"
              />
            </div>
            <div class="flex flex-wrap items-center gap-1 border-t border-default px-2 py-1.5">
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
                  variant="ghost"
                />
                <USelect
                  v-model="format"
                  :aria-label="t('monitor.format')"
                  :items="formatOptions"
                  variant="ghost"
                />
              </div>
            </div>
          </div>
        </section>
      </div>
    </div>
  </WorkspaceCard>
</template>
