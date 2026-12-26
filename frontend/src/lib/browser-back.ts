export function watchBrowserBack(listener: (event: NavigateEvent) => void, capture = false): () => void {
  const navigation = (window as Partial<Pick<Window, "navigation">>).navigation;
  const onNavigate = (event: NavigateEvent) => {
    const isUsersTraversal = event.navigationType === "traverse" && event.userInitiated;
    if (isUsersTraversal && event.cancelable && !event.defaultPrevented) listener(event);
  };
  navigation?.addEventListener("navigate", onNavigate, { capture });
  return () => navigation?.removeEventListener("navigate", onNavigate, { capture });
}

export function leaveTo(key: string): void {
  const silence = (event: Event) => event.stopImmediatePropagation();
  window.addEventListener("beforeunload", silence, { capture: true });
  const { committed, finished } = window.navigation.traverseTo(key);
  void Promise.allSettled([committed, finished]).then(() =>
    window.removeEventListener("beforeunload", silence, { capture: true }),
  );
}
