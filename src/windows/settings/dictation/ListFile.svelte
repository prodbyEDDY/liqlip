<script lang="ts">
  // "Sample" and "Import" in the header of a dictation list (lists.ts). An import adds to the list
  // and is undone from the toast; what cannot be read says why.
  import Button from "$lib/components/Button.svelte";
  import { saveTextFile } from "$lib/ipc/commands";
  import { errorMessage } from "$lib/ipc/errors";
  import { getLocale, t } from "$lib/i18n/index.svelte";
  import { formatCount } from "../logic";
  import { settings } from "../settings.svelte";
  import { toasts } from "../ui.svelte";
  import { importText } from "./listImport";
  import { decodeText, LIST_FILE_MAX, replacementRow, sampleFile, type ListKind } from "./lists";

  let { kind }: { kind: ListKind } = $props();
  let input = $state<HTMLInputElement>();
  let saving = $state(false);

  async function sample() {
    const d = settings.value!.dictation;
    const rows = kind === "vocabulary" ? [...d.vocabulary] : d.replacements.map(replacementRow);
    saving = true;
    try {
      const path = await saveTextFile(t(`settings.dict.list.sampleFile.${kind}`), sampleFile(kind, getLocale() === "ru" ? "ru" : "en", rows));
      if (path) toasts.show({ message: t("settings.dict.list.saved", { path }), icon: "check", duration: 6000 });
    } catch (e) {
      toasts.show({ message: errorMessage(e), icon: "warning" });
    } finally {
      saving = false;
    }
  }

  async function read(e: Event) {
    const field = e.currentTarget as HTMLInputElement;
    const file = field.files?.[0];
    field.value = ""; // the same file can be chosen again
    if (!file) return;
    if (file.size > LIST_FILE_MAX) return toasts.show({ message: t("settings.dict.list.tooBig"), icon: "warning" });
    try {
      importText(kind, decodeText(new Uint8Array(await file.arrayBuffer())), (n) => formatCount(n, getLocale()));
    } catch {
      toasts.show({ message: t("settings.dict.list.unreadable"), icon: "warning" });
    }
  }
</script>

<div class="files">
  <Button variant="ghost" size="sm" icon="download" loading={saving} title={t("settings.dict.list.sample.title")} onclick={sample}>{t("settings.dict.list.sample")}</Button>
  <Button variant="secondary" size="sm" icon="upload" title={t("settings.dict.list.import.title")} onclick={() => input?.click()}>{t("settings.dict.list.import")}</Button>
  <input bind:this={input} type="file" accept=".txt,.md,.csv,.tsv,text/plain" hidden onchange={read} />
</div>

<style>
  .files {
    display: flex;
    gap: 4px;
  }
</style>
