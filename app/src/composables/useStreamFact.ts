import { useI18n } from "vue-i18n";
import { formatFigure } from "@/utils/figure";
import type { Fact } from "@/components/session/FactList.vue";
import type { AudioStats } from "@/types/Session";

export function useStreamFact() {
  const { t, locale } = useI18n();

  function fact(key: string, value: number): Fact {
    const shown = Math.round(value);
    return {
      key,
      figure: formatFigure(shown, locale.value),
      unit: t(`session.facts.${key}`, shown),
    };
  }

  function soundFacts(audio: AudioStats | null) {
    return audio ? [fact("glitches", audio.underruns + audio.overflows + audio.packetsLost)] : [];
  }

  return { fact, soundFacts };
}
