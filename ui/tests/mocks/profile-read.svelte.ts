/** A users store whose profile read a test can change, reactive as the real one is. */
export const profile = $state<{
  currentUser: Record<string, unknown> | null;
  profileRead: string;
  loading: boolean;
  error: string | null;
}>({ currentUser: null, profileRead: 'unread', loading: false, error: null });
