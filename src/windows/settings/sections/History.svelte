<script lang="ts">
  // History (SPEC §4): is it recording now, what is kept and for how long, text in images (what
  // makes them searchable), and — last — how to erase.
  import Erase from "../history/Erase.svelte";
  import Kinds from "../history/Kinds.svelte";
  import Limits from "../history/Limits.svelte";
  import Pause from "../history/Pause.svelte";
  import ImageText from "../screenshot/ImageText.svelte";
</script>

<Pause />
<Limits />
<Kinds />
<ImageText />
<Erase />
