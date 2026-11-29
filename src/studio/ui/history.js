// The undo stack: whole source texts, as `set_source` takes them.

export class History {
  constructor(limit = 100) {
    this.limit = limit;
    this.undos = [];
    this.redos = [];
  }

  /** Remembers the text an edit started from. A new edit ends the redo chain. */
  record(before) {
    if (this.undos[this.undos.length - 1] === before) return;
    this.undos.push(before);
    if (this.undos.length > this.limit) this.undos.shift();
    this.redos = [];
  }

  /** The text to go back to, given the current one; null when there is nothing to undo. */
  undo(current) {
    if (!this.undos.length) return null;
    this.redos.push(current);
    return this.undos.pop();
  }

  redo(current) {
    if (!this.redos.length) return null;
    this.undos.push(current);
    return this.redos.pop();
  }

  get canUndo() {
    return this.undos.length > 0;
  }

  get canRedo() {
    return this.redos.length > 0;
  }
}
