import type { ConnectionStatus, ScreenshotFormat, ScreenshotFrame } from '@/shared/types/monitor';

export function previewFrameUrl(
  connection: ConnectionStatus,
  frame: ScreenshotFrame,
  format: ScreenshotFormat,
): string | null {
  return connection.state === 'connected' && connection.revision === frame.revision
    ? `data:image/${format};base64,${frame.data}`
    : null;
}
