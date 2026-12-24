<script lang="ts">
  // The keyword of a snippet (SPEC §3.10): typed in any window, it turns into the snippet's text.
  // Shared by the shelf's snippet sheet and the settings editor. The parent saves the value;
  // `issue` tells it when not to.
  import { onMount } from "svelte";
  import Ico from "$lib/components/Ico.svelte";
  import { snippetsList } from "$lib/ipc/commands";
  import { t } from "$lib/i18n/index.svelte";
  import { KEYWORD_MAX, KEYWORD_MIN, keywordIssue, type KeywordIssue, type KeywordOwner } from "./keyword";

  interface Props {
    value: string;
    issue?: KeywordIssue | null;
    /** The snippet being edited (its own keyword is not a conflict). */
    snippetId: number | null;
    size?: "md" | "lg";
    disabled?: boolean;
    oninput?: () => void;
    onblur?: () => void;
  }
  let { value = $bindable(), issue = $bindable(null), snippetId, size = "md", disabled = false, oninput, onblur }: Props = $props();
  const uid = $props.id();

  let others = $state.raw<readonly KeywordOwner[]>([]);
  // Without the list the store still refuses an exact duplicate.
  onMount(() => void snippetsList("").then((l) => (others = l)).catch(() => {}));

  const found = $derived(keywordIssue(value, snippetId, others));
  $effect(() => {
    issue = found;
  });

  const message = $derived.by(() => {
    if (!found) return null;
    switch (found.kind) {
      case "taken":
        return t("snippets.keyword.taken", { name: found.name });
      case "clash":
        return t("snippets.keyword.clash", { keyword: found.keyword, name: found.name });
      case "short":
        return t("snippets.keyword.short", { n: KEYWORD_MIN });
      case "long":
        return t("snippets.keyword.long", { n: KEYWORD_MAX });
      default:
        return t(`snippets.keyword.${found.kind}`);
    }
  });
</script>

<div class="field">
  <label class="field__label" class:field__label--lg={size === "lg"} for="{uid}-k">{t("snippets.keyword")}</label>
  <input
    id="{uid}-k"
    class="input selectable"
    class:input--lg={size === "lg"}
    type="text"
    spellcheck="false"
    autocomplete="off"
    placeholder={t("snippets.keyword.placeholder")}
    bind:value
    {disabled}
    aria-invalid={!!found || undefined}
    aria-describedby="{uid}-d"
    oninput={() => oninput?.()}
    onblur={() => onblur?.()}
  />
  {#if message}
    <p class="note note--error" id="{uid}-d" role="alert"><Ico name="warning" size={14} />{message}</p>
  {:else}
    <p class="note" id="{uid}-d">{t("snippets.keyword.desc")}</p>
  {/if}
</div>

<style>
  .field {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .field__label {
    color: var(--color-ink);
    font-size: var(--text-secondary);
    font-weight: 600;
  }
  .field__label--lg {
    font-size: var(--text-row);
  }
  .input {
    height: var(--h-md);
    padding: 0 14px;
    border: 0;
    border-radius: 999px;
    background: var(--color-track);
    color: var(--color-ink);
    font-family: var(--font-mono);
    font-size: var(--text-row);
    outline: none;
    transition: var(--tr-control);
  }
  .input--lg {
    height: var(--h-lg);
    padding: 0 16px;
  }
  .input:hover:not(:focus, :disabled) {
    background: var(--color-hover);
  }
  .input:focus {
    outline: var(--focus-ring);
    outline-offset: var(--focus-offset);
  }
  .input::placeholder {
    color: var(--color-ink-3);
  }
  .input:disabled {
    opacity: 0.5;
  }
  .note {
    display: flex;
    align-items: flex-start;
    gap: 7px;
    margin: 0;
    color: var(--color-ink-3);
    font-size: var(--text-secondary);
    line-height: var(--text-secondary--line-height);
  }
  .note--error {
    color: var(--color-ink);
    font-weight: 600;
  }
  .note :global(.ico) {
    flex: 0 0 auto;
    margin-top: 2px;
  }
</style>
