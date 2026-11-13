/**
 * Cowork disabled - local only mode.
 */

class Cowork {
  active = $state(false);
  sessions = $state<any[]>([]);

  isLive(_pageId: string): boolean {
    return false;
  }

  async init() {}
  async startSession(_pageId: string) {}
  async endSession(_sessionId?: string) {}
}

export const cowork = new Cowork();
