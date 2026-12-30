import { saveSettings } from '../settings';
import { storageChange, type Change, type Destination } from './destinations';

// Keep edits when following a link to the access details and back within Settings.
export class StorageDraft {
  changes = $state<Change[]>([]);
  saving = $state(false);

  select(change: Change, saved: Destination) {
    if (this.saving) return;
    const { library, category, destination } = change;
    this.changes = this.changes.filter(
      (item) => item.library !== library || item.category !== category
    );
    if (destination !== saved) this.changes.push(change);
  }

  async save(changes: Change[], exportExisting = false) {
    if (this.saving || !changes.length) return false;
    this.saving = true;
    try {
      const saved = await saveSettings({
        storage: storageChange(changes),
        ...(exportExisting ? { export_existing: true } : {})
      });
      if (saved) this.changes = [];
      return saved;
    } finally {
      this.saving = false;
    }
  }
}
