import { afterEach, expect, it, vi } from 'vitest';
import { effectScope, ref } from 'vue';

import { screenshot } from './ipc';
import { usePreview } from './preview';

vi.mock('./ipc', () => ({ screenshot: vi.fn() }));
afterEach(() => {
  vi.useRealTimers();
});

it('截图失败时清空旧帧并降低重试频率，暂停和断开时停止截图', async () => {
  vi.useFakeTimers();
  const source = ref<number | null>(1);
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
    source.value = null;
    preview.running.value = true;
    await vi.advanceTimersByTimeAsync(1000);
    expect(preview.imageUrl.value).toBeNull();
    expect(screenshot).toHaveBeenCalledTimes(count);
  } finally {
    scope.stop();
  }
});

it('暂停时直接换到另一来源也会清除上一窗口的画面', async () => {
  const source = ref<number | null>(1);
  vi.mocked(screenshot).mockResolvedValueOnce('desktop');
  const scope = effectScope();
  const preview = scope.run(() => usePreview(source))!;
  try {
    await vi.waitFor(() => expect(preview.imageUrl.value).toContain('desktop'));
    preview.running.value = false;
    source.value = 2;
    expect(preview.imageUrl.value).toBeNull();
  } finally {
    scope.stop();
  }
});

it('临时预览切换时忽略迟到的旧帧，并在上一帧结束后立即请求新来源', async () => {
  vi.useFakeTimers();
  const source = ref(1);
  const scope = effectScope();
  let finishOld!: (value: string) => void;
  let finishNew!: (value: string) => void;
  const oldFrame = new Promise<string>((resolve) => {
    finishOld = resolve;
  });
  const newFrame = new Promise<string>((resolve) => {
    finishNew = resolve;
  });
  vi.mocked(screenshot).mockReset().mockReturnValueOnce(oldFrame).mockReturnValueOnce(newFrame);
  const preview = scope.run(() => usePreview(source))!;
  try {
    source.value = 2;
    finishOld('old');
    await vi.advanceTimersByTimeAsync(0);
    expect(screenshot).toHaveBeenLastCalledWith(2, 1280, 720, 'jpeg');
    expect(preview.imageUrl.value).toBeNull();
    finishNew('new');
    await vi.advanceTimersByTimeAsync(0);
    expect(preview.imageUrl.value).toContain('new');
  } finally {
    scope.stop();
  }
});

it('离开再回到同一来源时不再显示之前请求的错误', async () => {
  vi.useFakeTimers();
  const source = ref(1);
  const scope = effectScope();
  vi.mocked(screenshot)
    .mockReset()
    .mockRejectedValueOnce({ kind: 'captureFailed' })
    .mockResolvedValue('fresh');
  const preview = scope.run(() => usePreview(source))!;
  try {
    source.value = 2;
    source.value = 1;
    await vi.advanceTimersByTimeAsync(0);
    expect(preview.error.value).toBeNull();
    expect(preview.imageUrl.value).toContain('fresh');
  } finally {
    scope.stop();
  }
});
