<script setup lang="ts">
import { normalizeBackendError, formatBackendError } from '@/shared/errors';
import { useTranslatedToast } from '@/shared/i18n/toast';
import { useAppI18n } from '@/shared/i18n';
import {
  useAutomationTask,
  type CommandResult,
  type AutomationTask,
} from '@/features/automation/useAutomationTask';
import { selectedSource } from '@/features/monitor/connection';
import { archiveScanWorkerType } from '@/features/archiveScan/workerType';
import { computed, type ComputedRef } from 'vue';

const { t } = useAppI18n();

const { phase, isActive, canStart, canStop, tryStart, tryStop }: AutomationTask<'archiveScan'> =
  useAutomationTask('archiveScan');

const needsGame = computed(
  (): boolean =>
    canStart.value && archiveScanWorkerType.value === 'production' && !selectedSource.value,
);
const toast = useTranslatedToast();
async function toggleScan(): Promise<CommandResult | undefined> {
  try {
    return await (canStart.value
      ? tryStart({ workerType: archiveScanWorkerType.value })
      : tryStop());
  } catch (error: unknown) {
    const facts = normalizeBackendError(error, { operation: 'automation' });
    toast.add({ color: 'error' }, () => ({
      title: t('scan.error.title'),
      description: formatBackendError(facts),
    }));
  }
}

const scanButtonLabel: ComputedRef<string> = computed((): string => {
  if (phase.value === 'stopping') return t('scan.stopping');
  if (phase.value === 'blocked') return t('scan.blocked');
  if (phase.value === 'running') {
    return t('scan.stop');
  }
  return archiveScanWorkerType.value === 'simulation' ? t('scan.simulate') : t('scan.start');
});
</script>

<template>
  <UButton
    v-if="needsGame"
    icon="i-lucide-monitor"
    :label="t('monitor.select')"
    size="sm"
    to="/monitor"
    variant="outline"
  />
  <UButton
    v-else
    :color="isActive ? 'error' : archiveScanWorkerType === 'simulation' ? 'warning' : 'success'"
    :disabled="!canStart && !canStop"
    :icon="isActive ? 'i-lucide-square' : 'i-lucide-play'"
    :label="scanButtonLabel"
    @click="toggleScan"
  >
    <template #trailing>
      <UKbd class="bg-transparent font-bold text-inherit ring-current/30" size="sm" value="'" />
    </template>
  </UButton>
</template>
