<script setup lang="ts">
import { useI18n } from "vue-i18n";
import HCard from "@/components/c/hCard.vue";
import HEmpty from "@/components/c/hEmpty.vue";
import HFlex from "@/components/c/hFlex.vue";
import AddHostForm from "@/components/AddHostForm.vue";
import DiscoveredHostList from "@/components/DiscoveredHostList.vue";
import HostCard from "@/components/HostCard.vue";
import HostRestartPanel from "@/components/HostRestartPanel.vue";
import SessionPanel from "@/components/SessionPanel.vue";
import { useHostsStore } from "@/stores/hosts";
import { useSessionStore } from "@/stores/session";

const hostsStore = useHostsStore();
const sessionStore = useSessionStore();
const { t } = useI18n();
</script>

<template>
  <h-flex vertical :size="16">
    <transition mode="out-in" name="fade">
      <host-restart-panel v-if="sessionStore.reconnecting" />
      <session-panel v-else-if="sessionStore.connected" />
    </transition>
    <transition mode="out-in" name="fade">
      <h-empty v-if="hostsStore.hosts.length === 0" :description="t('hosts.empty')" />
      <h-flex v-else vertical :size="12">
        <host-card v-for="host in hostsStore.hosts" :key="host.address" :host="host" />
      </h-flex>
    </transition>
    <h-card size="small" :title="t('hosts.discoveredTitle')">
      <discovered-host-list />
    </h-card>
    <h-card size="small" :title="t('hosts.addTitle')">
      <p class="help-text">{{ t("hosts.addHelp") }}</p>
      <add-host-form />
    </h-card>
  </h-flex>
</template>
