<script setup lang="ts">
import { getCloudStatus, openCloudGame } from '@/features/cloud/ipc';
import { formatBackendError, normalizeBackendError } from '@/shared/errors';
import { useAppI18n } from '@/shared/i18n';
import { useTranslatedToast } from '@/shared/i18n/toast';
import type { CloudStatus } from '@/shared/types/cloud';
import { computed, onBeforeUnmount, onMounted, ref, type ComputedRef } from 'vue';

/** 轮询间隔：够快发现浏览器被关闭，又不至于频繁连接调试端口。 */
const POLL_INTERVAL_MS = 5000;

const { t } = useAppI18n();
const toast = useTranslatedToast();

const status = ref<CloudStatus | null>(null);
const opening = ref(false);

const label: ComputedRef<string> = computed((): string => {
  if (opening.value) return t('scan.cloud.opening');
  if (status.value?.ready) return t('scan.cloud.ready');
  if (status.value?.running) return t('scan.cloud.notReady');
  return t('scan.cloud.open');
});

const disabled = computed((): boolean => opening.value || status.value?.ready === true);
const color = computed((): 'success' | 'neutral' => (status.value?.ready ? 'success' : 'neutral'));

async function refresh(): Promise<void> {
  try {
    status.value = await getCloudStatus();
  } catch {
    // 状态查询失败不打扰用户，保留上一次结果。
  }
}

async function open(): Promise<void> {
  if (opening.value) return;
  opening.value = true;
  try {
    status.value = await openCloudGame();
    if (!status.value.ready) {
      toast.add({ color: 'warning' }, () => ({
        title: t('scan.cloud.notReadyTitle'),
        description: t('scan.cloud.notReadyTip'),
      }));
    }
  } catch (error: unknown) {
    const facts = normalizeBackendError(error, { operation: 'screenshot' });
    toast.add({ color: 'error' }, () => ({
      title: t('scan.cloud.errorTitle'),
      description: formatBackendError(facts),
    }));
  } finally {
    opening.value = false;
  }
}

let timer: ReturnType<typeof setInterval> | null = null;

onMounted(() => {
  void refresh();
  timer = setInterval(() => void refresh(), POLL_INTERVAL_MS);
});

onBeforeUnmount(() => {
  if (timer !== null) clearInterval(timer);
});
</script>

<template>
  <UTooltip :text="label">
    <UButton
      :aria-label="label"
      :color="color"
      :disabled="disabled"
      icon="i-lucide-cloud"
      :loading="opening"
      size="sm"
      variant="outline"
      @click="open"
    />
  </UTooltip>
</template>
