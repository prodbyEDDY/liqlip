<script lang="ts">
  // History and privacy (SPEC §4, §2.4) — one question, "what does Liqlip remember about me?":
  // how long, what never gets in, a pause, and how to erase.
  import Erase from "../history/Erase.svelte";
  import Limits from "../history/Limits.svelte";
  import Pause from "../history/Pause.svelte";
  import What from "../history/What.svelte";
</script>

<Limits />
<What />
<Pause />
<Erase />
