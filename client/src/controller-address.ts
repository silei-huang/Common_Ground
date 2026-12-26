/** Browser-local Controller Gateway selection; never proxied through the Web host. */
export function normalizeControllerAddress(input: string): string {
  let value = input.trim();
  if (!value) throw Error("请输入控制端地址");
  if (!/^[a-z][a-z0-9+.-]*:\/\//i.test(value)) value = "http://" + value;
  let url: URL;
  try {
    url = new URL(value);
  } catch {
    throw Error("控制端地址格式无效");
  }
  if (url.protocol === "ws:") url.protocol = "http:";
  else if (url.protocol === "wss:") url.protocol = "https:";
  if (
    !["http:", "https:"].includes(url.protocol) ||
    url.username ||
    url.password ||
    url.pathname !== "/" ||
    url.search ||
    url.hash
  )
    throw Error("请使用不含路径或凭据的 HTTP(S) 控制端地址");
  return url.origin;
}
export function browserControllerAddress(
  input: string,
  pageProtocol: string,
): string {
  const address = normalizeControllerAddress(input);
  if (pageProtocol === "https:" && address.startsWith("http:"))
    throw Error(
      "安全网页可能禁止连接不安全的本地地址，请使用可信 HTTPS 控制端",
    );
  return address;
}
export class BattleAddressError extends Error {}
/** Validate transport security without changing the server-provided address. */
export function browserBattleAddress(
  input: string,
  pageProtocol: string,
): string {
  let url: URL;
  try {
    url = new URL(input);
  } catch {
    throw new BattleAddressError("战斗地址格式无效");
  }
  if (
    !["ws:", "wss:"].includes(url.protocol) ||
    url.username ||
    url.password ||
    url.hash
  )
    throw new BattleAddressError("战斗地址无效");
  if (pageProtocol === "https:" && url.protocol !== "wss:")
    throw new BattleAddressError(
      "HTTPS 页面需要可信 WSS 战斗地址，请联系服务器管理员",
    );
  return input;
}
export function battleConnectionMessage(error: unknown): string {
  return error instanceof BattleAddressError
    ? error.message
    : "战斗连接失败，请取消准备后重新准备";
}
/** An A authorization remains pinned to its previously approved Battle URL. */
export function requireAuthorizationBattleAddress(
  actual: string,
  expected?: string,
): void {
  if (expected !== undefined && actual !== expected)
    throw Error(
      "此授权绑定的 Battle 地址与服务器当前地址不同；请在新入口重新申请授权，旧授权不会自动撤销",
    );
}
