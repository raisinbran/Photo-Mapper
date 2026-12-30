<script lang="ts">
  import { formatDate, formatName, parseDate, type DateFormat } from './dates.svelte';

  /**
   * A date box written in the chosen format. The system's date box can't be: it follows the
   * computer's region. It stays behind the calendar button, for picking a day.
   */
  type Props = {
    /** `YYYY-MM-DD`, or '' for none. */
    value: string;
    format: DateFormat;
    label: string;
    min?: string;
    max?: string;
    disabled?: boolean;
  };
  let { value = $bindable(), format, label, min, max, disabled = false }: Props = $props();

  /** What was typed and could not be read; null while the box shows the value. */
  let refused = $state<string | null>(null);
  const uid = $props.id();

  function typed(text: string) {
    const next = text.trim() === '' ? '' : parseDate(text, format);
    refused = next === null ? text : null;
    if (next !== null) value = next;
  }
  /** Applies as soon as the date is typed out in full, without waiting for Enter. */
  function typing(text: string) {
    const next = parseDate(text, format);
    if (next !== null && formatDate(next, format) === text) typed(text);
  }
  function openCalendar(input: HTMLInputElement) {
    try {
      input.showPicker();
    } catch {
      // Without showPicker the click itself opens the system's calendar.
    }
  }
</script>

<div class="date-field">
  <span class="boxes">
    <input
      class="text"
      type="text"
      aria-label={label}
      placeholder={formatName(format)}
      autocomplete="off"
      spellcheck="false"
      {disabled}
      value={refused ?? formatDate(value, format)}
      aria-invalid={refused === null ? undefined : 'true'}
      aria-describedby={refused === null ? undefined : `${uid}-error`}
      oninput={(e) => typing(e.currentTarget.value)}
      onchange={(e) => typed(e.currentTarget.value)}
    />
    <span class="calendar" class:off={disabled}>
      <span aria-hidden="true">▦</span>
      <input
        type="date"
        aria-label={`${label}: calendar`}
        {min}
        {max}
        {disabled}
        {value}
        onchange={(e) => {
          refused = null;
          value = e.currentTarget.value;
        }}
        onclick={(e) => openCalendar(e.currentTarget)}
      />
    </span>
  </span>
  {#if refused !== null}
    <span class="error" id={`${uid}-error`} role="alert">Use {format === 'Mmm D, YYYY' ? 'a date like Dec 05, 2026' : format}.</span>
  {/if}
</div>

<style>
  .date-field {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    min-width: 0;
  }
  .boxes {
    display: flex;
    align-items: center;
    gap: var(--space-1);
  }
  .text {
    flex: 1;
    min-width: 0;
    width: 8.5rem;
    height: var(--control-height);
    padding: 0 var(--space-2);
    border: 1px solid var(--color-border);
    border-radius: var(--radius-control);
    background: var(--color-card-inset);
    color: var(--color-text);
    font: inherit;
  }
  .calendar {
    position: relative;
    display: grid;
    place-items: center;
    flex: none;
    width: var(--control-height);
    height: var(--control-height);
    border-radius: var(--radius-control);
    background: var(--color-control);
  }
  .calendar.off {
    opacity: 0.6;
  }
  .calendar:focus-within {
    outline: 2px solid var(--color-accent);
  }
  .calendar input {
    position: absolute;
    inset: 0;
    width: 100%;
    opacity: 0;
    cursor: pointer;
  }
  .calendar input:disabled {
    cursor: default;
  }
  .error {
    font-size: var(--text-sm);
    color: var(--color-danger);
  }
</style>
