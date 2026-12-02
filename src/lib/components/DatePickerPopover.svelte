<script lang="ts">
  import DatePicker from '../db/DatePicker.svelte';
  import Popover from '../db/Popover.svelte';
  import { t } from '../i18n';
  import { ui, type DatePickerPopoverState } from '../ui.svelte';

  let { picker: request }: { picker: DatePickerPopoverState } = $props();
  // svelte-ignore state_referenced_locally (fixed for this popover's life)
  const picker = request;

  function closeOnly() {
    if (ui.datePicker === picker) ui.datePicker = null;
  }

  function cancel() {
    closeOnly();
    picker.onCancel?.();
  }
</script>

<Popover anchor={picker.anchor} width={256} onclose={cancel} label={t('editor.slash.insertDate.title')}>
  <DatePicker
    value={picker.value ? { start: picker.value } : null}
    simple
    withTime={!!picker.withTime}
    repeat={picker.repeat ?? 'none'}
    until={picker.until ?? null}
    onsubmit={picker.onPickReminder ? (res) => { closeOnly(); picker.onPickReminder?.(res); } : undefined}
    onremove={picker.onRemove ? () => { closeOnly(); picker.onRemove?.(); } : undefined}
    onchange={(v) => {
      if (v?.start) {
        const picked = picker.withTime ? v.start.slice(0, 16) : v.start.slice(0, 10);
        closeOnly();
        picker.onPick(picked);
      }
    }}
  />
</Popover>
