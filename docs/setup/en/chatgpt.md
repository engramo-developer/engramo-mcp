# Connect EngrAmo to ChatGPT

[← All guides](README.md)

Works at chatgpt.com and in the ChatGPT apps. You set it up once and it's available everywhere you sign in to
ChatGPT. Takes about 2 minutes.

> This connection has no card audio. For audio, see [Claude Desktop with audio](claude-desktop-audio.md)
> or [Antigravity with audio](antigravity-audio.md).

## What you need

- A ChatGPT account
- An EngrAmo account (create one at <https://study.engramo.app> if you don't have one)

## Steps

EngrAmo is listed in the ChatGPT app directory, so there's nothing to set up by hand.

1. On a computer, open <https://chatgpt.com> and sign in.
2. Open **Apps** in the sidebar (or **Settings → Apps & Connectors**) and search for **EngrAmo**.
3. Click **EngrAmo**, then **Connect**.
4. An EngrAmo sign-in page opens. Sign in with your **EngrAmo email and password**.
5. Click **Approve** to let ChatGPT use your EngrAmo account.
6. You're back in ChatGPT, and EngrAmo shows as connected.

## Check that it works

1. Start a new chat.
2. Click **+** next to the message box, open **More**, and choose **EngrAmo**.
3. Type:

   ```text
   Show my EngrAmo catalogs.
   ```

ChatGPT asks you to confirm before it changes anything in your account (for example, creating cards).
Click **Confirm**.

## If you can't find EngrAmo in the directory

On a Business or Enterprise workspace, an admin may need to allow EngrAmo first. If the directory isn't
available to you, you can add EngrAmo by its address in **developer mode** (not on every plan):

1. In ChatGPT, open **Settings** → **Apps & Connectors** (called **Connectors** in some versions) →
   **Advanced settings**, and turn on **Developer mode**.
2. Back in **Apps & Connectors**, click **Create**.
3. Fill in:
   - **Name:** `EngrAmo`
   - **MCP server URL:** `https://mcp.engramo.app/`
   - **Authentication:** `OAuth`
4. Tick the box confirming you trust this app, click **Create**, and continue from step 4 above.

## Disconnect

In ChatGPT: **Settings → Apps & Connectors → EngrAmo → Disconnect**. Or in the EngrAmo app:
**Settings → Connected apps**.
