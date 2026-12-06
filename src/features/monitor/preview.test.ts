import { describe, expect, it } from 'vitest';
import type { ConnectionStatus } from '@/shared/types/monitor';
import { previewFrameUrl } from './preview';

describe('游戏画面预览', () => {
  const connection = {
    state: 'connected',
    sourceKind: 'desktop',
    title: 'Endfield',
    revision: 3,
  } satisfies ConnectionStatus;

  it('来源切换后丢弃旧窗口迟到的画面', () => {
    expect(previewFrameUrl(connection, { revision: 1, data: 'YWJj' }, 'jpeg')).toBeNull();
    expect(previewFrameUrl(connection, { revision: 3, data: 'YWJj' }, 'webp')).toBe(
      'data:image/webp;base64,YWJj',
    );
  });

  it('断开连接后仍在传输的画面不重新出现', () => {
    expect(
      previewFrameUrl({ state: 'disconnected' }, { revision: 3, data: 'YWJj' }, 'jpeg'),
    ).toBeNull();
  });
});
