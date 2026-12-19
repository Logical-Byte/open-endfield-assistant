<script setup lang="ts">
import WorkspaceCard from '@/components/layout/WorkspaceCard.vue';
import { gameConnection, sourceLabels } from '@/features/monitor/connection';
import { usePreview } from '@/features/monitor/preview';
import { formatBackendError } from '@/shared/errors';
import { useAppI18n } from '@/shared/i18n';
import type { ConnectionStatus, ScreenshotFormat } from '@/shared/types/monitor';
import { computed } from 'vue';

const { t } = useAppI18n();

const formatOptions: { label: string; value: ScreenshotFormat }[] = [
  { label: 'JPEG', value: 'jpeg' },
  { label: 'PNG', value: 'png' },
  { label: 'WebP', value: 'webp' },
];
const fpsOptions = [0.5, 1, 2, 5, 10, 30].map(
  (value: number): { label: string; value: number } => ({ label: `${value} FPS`, value }),
);

const { fps, format, running, imageUrl, error } = usePreview(gameConnection);
type ConnectedSource = Extract<ConnectionStatus, { state: 'connected' }>;
const source = computed((): ConnectedSource | null =>
  gameConnection.value.state === 'connected' ? gameConnection.value : null,
);
const previewAction = computed((): string => t(running.value ? 'monitor.pause' : 'monitor.resume'));
const errorSummary = computed((): string | null =>
  error.value ? formatBackendError(error.value) : null,
);
</script>

<template>
  <WorkspaceCard header-class="flex h-14 items-center">
    <template #header>
      <h1 class="text-lg font-semibold">{{ t('monitor.title') }}</h1>
    </template>
    <div class="flex min-h-full items-center justify-center px-3 py-5 sm:px-6">
      <div v-if="!source" class="w-full max-w-lg text-sm">
        <h2 class="text-xl font-semibold">{{ t('monitor.noGame') }}</h2>
        <p class="mt-2 text-muted">{{ t('monitor.autoConnect') }}</p>
        <section class="mt-6">
          <h3 class="flex items-center gap-2 font-semibold">
            <UIcon class="size-4 text-muted" name="i-lucide-monitor" />
            {{ t('monitor.desktop') }}
          </h3>
          <ol class="mt-2 list-decimal space-y-1 ps-5 text-toned">
            <li>{{ t('monitor.launch') }}</li>
            <li>{{ t('monitor.waitForWindow') }}</li>
          </ol>
        </section>
        <section class="mt-5 border-t border-default pt-5">
          <h3 class="flex items-center gap-2 font-semibold">
            <UIcon class="size-4 text-muted" name="i-lucide-cloud" />
            {{ t('monitor.browserCloud') }}
          </h3>
          <ol class="mt-2 list-decimal space-y-1 ps-5 text-toned">
            <li>{{ t('monitor.browser') }}</li>
            <li>{{ t('monitor.signIn') }}</li>
            <li>{{ t('monitor.keepTab') }}</li>
          </ol>
          <p class="mt-3 text-muted">{{ t('monitor.separateWindow') }}</p>
          <UButton
            class="mt-3"
            :label="t('monitor.goToCloud')"
            rel="noopener noreferrer"
            size="sm"
            target="_blank"
            to="https://endfield.hypergryph.com/cloud"
            trailing-icon="i-lucide-external-link"
            variant="outline"
          />
        </section>
      </div>
      <div v-else class="w-full max-w-lg">
        <h2 class="text-xl leading-tight font-semibold">
          {{ t(sourceLabels[source.sourceKind]) }}
        </h2>
        <p class="mt-2 text-sm wrap-anywhere text-muted">{{ source.title }}</p>

        <section aria-labelledby="preview-title" class="mt-6">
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
        </section>
      </div>
    </div>
  </WorkspaceCard>
</template>
