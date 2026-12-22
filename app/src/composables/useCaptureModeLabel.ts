import { useI18n } from "vue-i18n";
import { captureSize } from "@/utils/captureMode";
import type { CaptureMode } from "@/types/Capture";

export function useCaptureModeLabel() {
  const { t } = useI18n();

  return function captureModeLabel(mode: CaptureMode) {
    const label = `${captureSize(mode)} · ${t("settings.fpsValue", { fps: mode.fps })}`;
    return mode.isCompressed ? `${label} · ${t("captures.compressed")}` : label;
  };
}
