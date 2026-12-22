<script setup lang="ts">
import { type SourceGroup, selectedSource, selectSource } from '@/features/monitor/connection';
import { useAppI18n } from '@/shared/i18n';
import { useTranslatedToast } from '@/shared/i18n/toast';
import { computed, ref, watch } from 'vue';

const { group, busy } = defineProps<{ group: SourceGroup; busy: boolean }>();
const emit = defineEmits<{ hover: [id: number | null] }>();
const { t } = useAppI18n();
const toast = useTranslatedToast();
const detected = computed(() => group.sources.length > 0);
const expanded = ref(!detected.value);
watch(detected, (found) => {
  expanded.value = !found;
});
async function choose(id: number): Promise<void> {
  if (busy || selectedSource.value?.id === id) return;
  try {
    await selectSource(id);
  } catch {
    toast.add({ color: 'error' }, () => ({ title: t('monitor.selectFailed') }));
  }
}
</script>
<template>
  <section class="min-w-0 text-sm">
    <div class="mb-2 flex items-center gap-2 px-3 text-muted">
      <UIcon
        class="size-4 shrink-0"
        :name="group.kind === 'desktop' ? 'i-lucide-monitor' : 'i-lucide-cloud'"
      />
      <h2 class="font-medium">{{ group.name }}</h2>
      <UButton
        :aria-controls="'help-' + group.kind"
        :aria-expanded="expanded"
        :aria-label="t('monitor.help', { name: group.name })"
        class="-ml-2 text-muted"
        color="neutral"
        icon="i-lucide-circle-help"
        size="xs"
        variant="ghost"
        @click="expanded = !expanded"
      />
      <span
        :aria-label="t(detected ? 'monitor.detected' : 'monitor.noGame')"
        class="ml-auto size-2 shrink-0 rounded-full"
        :class="detected ? 'bg-success' : 'bg-accented'"
        role="img"
      />
    </div>
    <div v-if="detected" class="flex flex-col gap-1.5">
      <UTooltip
        v-for="source in group.sources"
        :key="source.id"
        :disabled="!busy || source.selected"
        :text="t('monitor.locked')"
      >
        <span
          class="flex min-w-0"
          @pointerenter="emit('hover', source.id)"
          @pointerleave="emit('hover', null)"
        >
          <UButton
            :aria-label="source.label"
            :aria-pressed="source.selected"
            class="min-w-0 flex-1 gap-2 px-3 py-2.5 text-sm"
            :color="source.selected ? 'primary' : 'neutral'"
            :disabled="busy && !source.selected"
            size="sm"
            :variant="source.selected ? 'subtle' : 'outline'"
            @click="choose(source.id)"
          >
            <UIcon
              class="size-4 shrink-0"
              :class="!source.selected && 'text-muted'"
              :name="source.selected ? 'i-lucide-circle-dot' : 'i-lucide-circle'"
            />
            {{ source.windowLabel }}
            <span v-if="busy && source.selected" class="ml-auto">{{ t('monitor.inUse') }}</span>
          </UButton>
        </span>
      </UTooltip>
    </div>
    <div
      v-show="expanded"
      :id="'help-' + group.kind"
      class="space-y-2 pr-3 pl-9 text-muted"
      :class="detected && 'mt-2'"
    >
      <p>{{ t(group.kind === 'desktop' ? 'monitor.launch' : 'monitor.browser') }}</p>
      <UButton
        v-if="group.kind === 'browserCloud'"
        class="p-0 text-toned hover:text-highlighted"
        color="neutral"
        :label="t('monitor.goToCloud')"
        rel="noopener noreferrer"
        size="sm"
        target="_blank"
        to="https://endfield.hypergryph.com/cloud"
        trailing-icon="i-lucide-external-link"
        variant="link"
      />
    </div>
  </section>
</template>
