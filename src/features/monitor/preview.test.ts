import { afterEach, expect, it, vi } from 'vitest';
import { effectScope, ref } from 'vue';
import type { ConnectionStatus } from '@/shared/types/monitor';
import { screenshot } from './ipc';
import { usePreview } from './preview';

vi.mock('./ipc', () => ({ screenshot: vi.fn() }));
afterEach(() => {
  vi.useRealTimers();
});

it('截图失败时清空旧帧并降低重试频率，暂停和断开时停止截图', async () => {
  vi.useFakeTimers();
  const source = ref<ConnectionStatus>({
    state: 'connected',
    sourceKind: 'desktop',
    title: 'Endfield',
  });
  const scope = effectScope();
  vi.mocked(screenshot)
    .mockResolvedValueOnce('first')
    .mockRejectedValueOnce({ kind: 'captureFailed' })
    .mockResolvedValue('recovered');
  const preview = scope.run(() => usePreview(source))!;
  try {
    await vi.advanceTimersByTimeAsync(0);
    expect(preview.imageUrl.value).toContain('first');
    preview.fps.value = 30;
    await vi.advanceTimersByTimeAsync(100);
    expect(preview.imageUrl.value).toBeNull();
    expect(preview.error.value).not.toBeNull();
    await vi.advanceTimersByTimeAsync(850);
    expect(screenshot).toHaveBeenCalledTimes(2);
    await vi.advanceTimersByTimeAsync(110);
    expect(preview.imageUrl.value).toContain('recovered');
    expect(preview.error.value).toBeNull();
    preview.running.value = false;
    const count = vi.mocked(screenshot).mock.calls.length;
    await vi.advanceTimersByTimeAsync(1000);
    expect(screenshot).toHaveBeenCalledTimes(count);
    source.value = { state: 'disconnected' };
    preview.running.value = true;
    await vi.advanceTimersByTimeAsync(1000);
    expect(preview.imageUrl.value).toBeNull();
    expect(screenshot).toHaveBeenCalledTimes(count);
  } finally {
    scope.stop();
  }
});

it('暂停时直接换到另一来源也会清除上一窗口的画面', async () => {
  const source = ref<ConnectionStatus>({
    state: 'connected',
    sourceKind: 'desktop',
    title: 'Endfield',
  });
  vi.mocked(screenshot).mockResolvedValueOnce('desktop');
  const scope = effectScope();
  const preview = scope.run(() => usePreview(source))!;
  try {
    await vi.waitFor(() => expect(preview.imageUrl.value).toContain('desktop'));
    preview.running.value = false;
    source.value = { state: 'connected', sourceKind: 'browserCloud', title: '云·终末地' };
    expect(preview.imageUrl.value).toBeNull();
  } finally {
    scope.stop();
  }
});
