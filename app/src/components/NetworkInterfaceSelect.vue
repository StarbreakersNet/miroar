<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import HSelect from "@/components/c/hSelect.vue";
import type { NetworkInterface } from "@/types/Network";

/** `null`: the system's choice */
const chosen = defineModel<string | null>({ required: true });

const { interfaces } = defineProps<{
  interfaces: NetworkInterface[];
}>();

const emit = defineEmits<{ opened: [] }>();

// Naive UI shows a null value as empty: the automatic choice needs a value of its own
const AUTOMATIC = "";

const { t } = useI18n();

const options = computed(() => {
  const listed = interfaces.map(network => ({
    label: t("network.interfaceOption", {
      name: network.name,
      addresses: network.addresses.join(", ") || t("network.noAddress"),
    }),
    value: network.name,
  }));
  const isMissing =
    chosen.value !== null && !interfaces.some(network => network.name === chosen.value);
  const missing = isMissing
    ? [{ label: t("network.interfaceMissing", { name: chosen.value }), value: chosen.value ?? "" }]
    : [];
  return [{ label: t("network.automatic"), value: AUTOMATIC }, ...listed, ...missing];
});

const selected = computed({
  get: () => chosen.value ?? AUTOMATIC,
  set: (value: string) => {
    chosen.value = value === AUTOMATIC ? null : value;
  },
});

function handleShow(isShown: boolean) {
  if (isShown) {
    emit("opened");
  }
}
</script>

<template>
  <h-select
    v-model:value="selected"
    class="network-interface-select"
    :options="options"
    @update:show="handleShow($event)" />
</template>

<style scoped lang="scss">
@use "@/assets/variables";

.network-interface-select {
  width: variables.$setting-field-width;
}
</style>
