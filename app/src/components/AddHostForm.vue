<script setup lang="ts">
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import HButton from "@/components/c/hButton.vue";
import HForm from "@/components/c/hForm.vue";
import HFormItem from "@/components/c/hFormItem.vue";
import HInput from "@/components/c/hInput.vue";
import { useLoader } from "@/composables/useLoader";
import { useHostsStore } from "@/stores/hosts";

const hostsStore = useHostsStore();
const adding = useLoader();
const { t } = useI18n();

const name = ref("");
const address = ref("");

const canAdd = computed(() => name.value.trim() !== "" && address.value.trim() !== "");

async function addHost() {
  const isAdded = await adding.run(() => hostsStore.add(name.value.trim(), address.value.trim()));
  if (isAdded) {
    name.value = "";
    address.value = "";
  }
}
</script>

<template>
  <h-form inline label-placement="top" @submit.prevent="addHost()">
    <h-form-item :label="t('hosts.name')">
      <h-input v-model:value="name" :placeholder="t('hosts.namePlaceholder')" />
    </h-form-item>
    <h-form-item :label="t('hosts.address')">
      <h-input v-model:value="address" class="mono" :placeholder="t('hosts.addressPlaceholder')" />
    </h-form-item>
    <h-form-item>
      <h-button attr-type="submit" :disabled="!canAdd" :loading="adding.loading" type="primary">
        {{ t("hosts.add") }}
      </h-button>
    </h-form-item>
  </h-form>
</template>
