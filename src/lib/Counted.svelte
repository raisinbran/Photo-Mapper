<script lang="ts">
  /** A text field with its character count in the bottom right corner (owner, 2026-12-29). The
   * field stops at the limit, and the count and border turn red there. */
  const id = $props.id();
  let {
    value = $bindable(),
    max,
    label,
    rows = 0,
    placeholder = '',
    disabled = false,
  }: { value: string; max: number; label: string; rows?: number; placeholder?: string; disabled?: boolean } = $props();
</script>

<!-- The count is outside the label, so the field's name is its label alone. -->
<div class="counted" class:full={value.length >= max}>
  <label for={id}>{label}</label>
  <div class="box" class:lines={rows}>
    {#if rows}
      <textarea {id} {rows} maxlength={max} {placeholder} {disabled} bind:value></textarea>
    {:else}
      <input {id} type="text" maxlength={max} {placeholder} {disabled} bind:value />
    {/if}
    <span class="count">{value.length} / {max}</span>
  </div>
</div>

<style>
  .counted {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }
  /* The count sits in the bottom right corner: beside a single line, under several. */
  .box {
    display: flex;
    align-items: flex-end;
    border: 1px solid var(--color-border);
    border-radius: var(--radius-control);
    background: var(--color-card-inset);
  }
  .box.lines {
    flex-direction: column;
  }
  .box:focus-within {
    outline: 2px solid var(--color-focus);
  }
  input,
  textarea {
    width: 100%;
    min-width: 0;
    border: none;
    outline: none;
    background: transparent;
    color: var(--color-text);
    font: inherit;
  }
  input {
    flex: 1;
    height: calc(var(--control-height) - 2px);
    padding: 0 var(--space-1) 0 var(--space-2);
  }
  textarea {
    padding: var(--space-1) var(--space-2) 0;
    resize: vertical;
  }
  .count {
    flex: none;
    padding: 0 var(--space-2) 2px 0;
    font-size: var(--text-xs);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    opacity: 0.7;
  }
  .full .box {
    border-color: var(--color-danger);
  }
  .full .count {
    color: var(--color-danger);
    opacity: 1;
  }
</style>
