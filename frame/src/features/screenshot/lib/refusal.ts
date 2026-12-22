import type { ScreenshotRefusalV1 } from "$shared/ipc/bindings";
import * as m from "$shared/i18n/messages";

const REASONS: Record<ScreenshotRefusalV1, () => string> = {
  no_page: m.screenshot_no_page,
  asleep: m.screenshot_asleep,
  hidden: m.screenshot_failed,
  full_screen: m.screenshot_full_screen,
  moved: m.screenshot_moved,
  too_large: m.screenshot_too_large,
  failed: m.screenshot_failed,
  gone: m.screenshot_failed,
  clipboard: m.screenshot_clipboard_failed,
  disk: m.screenshot_disk_failed,
};

/** Why there is no picture, or why it went nowhere. */
export const refusal = (reason: ScreenshotRefusalV1) => REASONS[reason]();
