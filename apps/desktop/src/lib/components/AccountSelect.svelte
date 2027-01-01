<script lang="ts">
  /** The accounts on this computer: choosing another locks the one in use. */
  import Select from "./Select.svelte";
  import { errorMessage, switchAccount, type AppStatus } from "../api";

  let {
    id,
    status,
    label = "Account",
    onchange,
    onerror,
  }: {
    id: string;
    status: AppStatus;
    label?: string;
    onchange: (status: AppStatus) => void;
    onerror: (text: string) => void;
  } = $props();

  const active = $derived(status.accounts.find((a) => a.active)?.id ?? "");
  let busy = $state(false);

  async function choose(next: string) {
    if (busy || next === active) return;
    busy = true;
    try {
      onchange(await switchAccount(next));
    } catch (e) {
      onerror(errorMessage(e));
    } finally {
      busy = false;
    }
  }
</script>

<Select
  {id}
  {label}
  value={active}
  disabled={busy}
  options={status.accounts.map((a) => [a.id, a.email] as const)}
  onchange={choose}
/>
