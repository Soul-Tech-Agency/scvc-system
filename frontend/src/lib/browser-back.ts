export function watchBrowserBack(listener: (event: NavigateEvent) => void, capture = false): () => void {
  const navigation = (window as Partial<Pick<Window, "navigation">>).navigation;
  const onNavigate = (event: NavigateEvent) => {
    const isUsersTraversal = event.navigationType === "traverse" && event.userInitiated;
    if (isUsersTraversal && event.cancelable && !event.defaultPrevented) listener(event);
  };
  navigation?.addEventListener("navigate", onNavigate, { capture });
  return () => navigation?.removeEventListener("navigate", onNavigate, { capture });
}
