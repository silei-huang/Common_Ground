# 输入生命周期诊断

默认关闭。仅在需要捕获断触时，在目标浏览器的开发者工具 Console 执行：

```js
localStorage.setItem('cg-input-trace', '1'); location.reload();
```

复现后，在同一页面执行 `copy(window.cgInputTrace.export())`，将剪贴板内容保存为文本文件；不支持 `copy` 的浏览器可以执行 `window.cgInputTrace.export()` 并复制返回文本。`window.cgInputTrace.clear()` 清空当前记录。禁用并刷新：

```js
localStorage.removeItem('cg-input-trace'); location.reload();
```

轨迹仅保留当前页面最近 4096 条，刷新或关闭页面即丢失。记录触点、坐标、操作归属、卡牌实例编号、已应用／呈现 Tick、连接状态和本地发送提交结果；不记录 WebSocket 消息内容、凭据或授权材料。`send.submitted` 只表示浏览器接受了发送调用，不证明服务端收到或执行。轨迹涉及操作坐标，分享前应自行检查。
