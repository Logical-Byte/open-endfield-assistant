import { normalizeBackendError, type ErrorFacts } from '@/shared/errors';
import type { ConnectionStatus, ScreenshotFormat } from '@/shared/types/monitor';
import { computed, ref, watch, type Ref } from 'vue';
import { screenshot } from './ipc';

export function usePreview(connection: Readonly<Ref<ConnectionStatus>>): {
  fps: Ref<number>;
  format: Ref<ScreenshotFormat>;
  running: Ref<boolean>;
  imageUrl: Ref<string | null>;
  error: Ref<ErrorFacts | null>;
} {
  const fps = ref(1);
  const format = ref<ScreenshotFormat>('jpeg');
  const running = ref(true);
  const imageUrl = ref<string | null>(null);
  const error = ref<ErrorFacts | null>(null);
  const enabled = computed((): boolean => connection.value.state === 'connected' && running.value);
  let capturing = false;

  async function capture(): Promise<void> {
    if (capturing || !enabled.value) return;
    capturing = true;
    const encoding = format.value;
    const source = connection.value;
    try {
      const data = await screenshot(1280, 720, encoding);
      if (!enabled.value || source !== connection.value) return;
      imageUrl.value = `data:image/${encoding};base64,${data}`;
      error.value = null;
    } catch (reason: unknown) {
      if (!enabled.value || source !== connection.value) return;
      imageUrl.value = null;
      error.value = normalizeBackendError(reason, { operation: 'screenshot' });
    } finally {
      capturing = false;
    }
  }

  const interval = computed((): number =>
    Math.max(error.value ? 1000 : 0, Math.round(1000 / fps.value)),
  );
  watch(
    connection,
    () => {
      imageUrl.value = null;
      error.value = null;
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
  return { fps, format, running, imageUrl, error };
}
