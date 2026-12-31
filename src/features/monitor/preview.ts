import { normalizeBackendError, type ErrorFacts } from '@/shared/errors';
import type { ScreenshotFormat } from '@/shared/types/monitor';
import { computed, onScopeDispose, ref, watch, type Ref } from 'vue';
import { screenshot } from './ipc';

interface PreviewFrame {
  imageUrl: string;
  contentWidth: number;
  contentHeight: number;
}

export function usePreview(sourceId: Readonly<Ref<number | null>>): {
  fps: Ref<number>;
  format: Ref<ScreenshotFormat>;
  running: Ref<boolean>;
  frame: Ref<PreviewFrame | null>;
  error: Ref<ErrorFacts | null>;
} {
  const fps = ref(1);
  const format = ref<ScreenshotFormat>('jpeg');
  const running = ref(true);
  const frame = ref<PreviewFrame | null>(null);
  const error = ref<ErrorFacts | null>(null);
  const enabled = computed((): boolean => sourceId.value !== null && running.value);
  let capturing = false;
  // 切换后即使回到同一个窗口，也不能让先前的请求覆盖当前预览。
  let generation = 0;
  onScopeDispose(() => {
    running.value = false;
  });

  async function capture(): Promise<void> {
    if (capturing || !enabled.value) return;

    const request = generation;
    const encoding = format.value;
    const source = sourceId.value;
    if (source === null) return;
    capturing = true;
    try {
      const { data, contentWidth, contentHeight } = await screenshot(source, 1280, 720, encoding);
      if (!enabled.value || request !== generation) return;
      frame.value = {
        imageUrl: `data:image/${encoding};base64,${data}`,
        contentWidth,
        contentHeight,
      };
      error.value = null;
    } catch (reason: unknown) {
      if (!enabled.value || request !== generation) return;
      frame.value = null;
      error.value = normalizeBackendError(reason, { operation: 'screenshot' });
    } finally {
      capturing = false;
      if (request !== generation) void capture();
    }
  }

  const interval = computed((): number =>
    Math.max(error.value ? 1000 : 0, Math.round(1000 / fps.value)),
  );
  watch(
    sourceId,
    () => {
      generation++;
      frame.value = null;
      error.value = null;
      void capture();
    },
    { flush: 'sync' },
  );
  watch(
    [enabled, interval],
    (
      [active, delay]: [boolean, number],
      [wasActive]: [boolean | undefined, number | undefined],
      onCleanup: (cleanup: () => void) => void,
    ) => {
      if (!active) return;
      if (!wasActive) void capture();
      const timer = setInterval(capture, delay);
      onCleanup(() => clearInterval(timer));
    },
    { immediate: true },
  );
  return { fps, format, running, frame, error };
}
