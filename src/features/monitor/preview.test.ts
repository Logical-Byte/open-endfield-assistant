import { afterEach, expect, it, vi } from 'vitest';
import { effectScope, ref } from 'vue';

import type { Screenshot } from '@/shared/types/monitor';
import { screenshot } from './ipc';
import { usePreview } from './preview';

function frame(
  data: string,
  contentWidth: number = 1600,
  contentHeight: number = 1000,
): Screenshot {
  return { data, contentWidth, contentHeight };
}

vi.mock('./ipc', () => ({ screenshot: vi.fn() }));
afterEach(() => {
  vi.useRealTimers();
});

it('截图失败时清空旧帧并降低重试频率，暂停和断开时停止截图', async () => {
  vi.useFakeTimers();
  const source = ref<number | null>(1);
  const scope = effectScope();
  vi.mocked(screenshot)
    .mockResolvedValueOnce(frame('first'))
    .mockRejectedValueOnce({ kind: 'captureFailed' })
    .mockResolvedValue(frame('recovered'));
  const preview = scope.run(() => usePreview(source))!;
  try {
    await vi.advanceTimersByTimeAsync(0);
    expect(preview.frame.value?.imageUrl).toContain('first');
    preview.fps.value = 30;
    await vi.advanceTimersByTimeAsync(100);
    expect(preview.frame.value).toBeNull();
    expect(preview.error.value).not.toBeNull();
    await vi.advanceTimersByTimeAsync(850);
    expect(screenshot).toHaveBeenCalledTimes(2);
    await vi.advanceTimersByTimeAsync(110);
    expect(preview.frame.value?.imageUrl).toContain('recovered');
    expect(preview.error.value).toBeNull();
    preview.running.value = false;
    const count = vi.mocked(screenshot).mock.calls.length;
    await vi.advanceTimersByTimeAsync(1000);
    expect(screenshot).toHaveBeenCalledTimes(count);
    source.value = null;
    preview.running.value = true;
    await vi.advanceTimersByTimeAsync(1000);
    expect(preview.frame.value).toBeNull();
    expect(screenshot).toHaveBeenCalledTimes(count);
  } finally {
    scope.stop();
  }
});

it('暂停时直接换到另一来源也会清除上一窗口的画面', async () => {
  const source = ref<number | null>(1);
  vi.mocked(screenshot).mockResolvedValueOnce(frame('desktop'));
  const scope = effectScope();
  const preview = scope.run(() => usePreview(source))!;
  try {
    await vi.waitFor(() => expect(preview.frame.value?.imageUrl).toContain('desktop'));
    preview.running.value = false;
    expect(preview.frame.value).toMatchObject({ contentWidth: 1600, contentHeight: 1000 });
    source.value = 2;
    expect(preview.frame.value).toBeNull();
  } finally {
    scope.stop();
  }
});

it('临时预览切换时忽略迟到的旧帧，并在上一帧结束后立即请求新来源', async () => {
  vi.useFakeTimers();
  const source = ref(1);
  const scope = effectScope();
  let finishOld!: (value: Screenshot) => void;
  let finishNew!: (value: Screenshot) => void;
  const oldFrame = new Promise<Screenshot>((resolve) => {
    finishOld = resolve;
  });
  const newFrame = new Promise<Screenshot>((resolve) => {
    finishNew = resolve;
  });
  vi.mocked(screenshot).mockReset().mockReturnValueOnce(oldFrame).mockReturnValueOnce(newFrame);
  const preview = scope.run(() => usePreview(source))!;
  try {
    source.value = 2;
    finishOld(frame('old'));
    await vi.advanceTimersByTimeAsync(0);
    expect(screenshot).toHaveBeenLastCalledWith(2, 1280, 720, 'jpeg');
    expect(preview.frame.value).toBeNull();
    finishNew(frame('new', 2560, 1080));
    await vi.advanceTimersByTimeAsync(0);
    expect(preview.frame.value).toEqual({
      imageUrl: 'data:image/jpeg;base64,new',
      contentWidth: 2560,
      contentHeight: 1080,
    });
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
    .mockResolvedValue(frame('fresh'));
  const preview = scope.run(() => usePreview(source))!;
  try {
    source.value = 2;
    source.value = 1;
    await vi.advanceTimersByTimeAsync(0);
    expect(preview.error.value).toBeNull();
    expect(preview.frame.value?.imageUrl).toContain('fresh');
  } finally {
    scope.stop();
  }
});
