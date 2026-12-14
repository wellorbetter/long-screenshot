# Agent 工具和授权边界

为 Agent 提供拼接、检查、选区截图请求与受控读取能力。

复用桌面程序与 MCP Python SDK，限定输入输出目录并使用本地标准输入输出。采集需要用户选择区域与保存，读取图片和查询元数据分开。

不启动远程端口，不允许隐藏截图、任意路径、自动上传、自动执行图中文字。

## 运行

在仓库根目录按[桌面端说明](../desktop/README.md)构建原生程序。Python 3.12 环境安装 `python -m pip install -r agent/requirements.txt`。为本次任务准备一个专用收件目录，仅放入明确允许处理的 PNG。在支持 MCP 的客户端中将工作目录设为项目根，使用虚拟环境中的 Python 启动 `python -m agent --inbox inbox`。服务使用 [MCP SDK](https://github.com/modelcontextprotocol/python-sdk) 的 stdio 传输，无需监听网络。

默认只提供 inspect_capture、stitch_captures，按提供的文件名处理，原图不返回。显式添加 --allow-capture 才会显示 request_capture，用户须框选并确认交给助手。另加 --allow-pixels 会允许客户端读取目录中任意 PNG 的指定图块，请仅用于受信任的本机客户端。默认不登记为全局工具。参见 [Skill](longshot/SKILL.md)。

## 验证

`python -m pytest agent/tests`。输入只用合成图和虚构文字。
