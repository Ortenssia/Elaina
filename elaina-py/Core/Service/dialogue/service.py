from __future__ import annotations

from typing import Generator

from Loader.config_loader import RuntimeConfig
from Service.providers.client_factory import build_openai_compat_clients
from Service.dialogue.chat_runner import run_agent_chat_with_tools
from Service.dialogue.stream_runner import stream_agent_chat
from Service.dialogue.bilingual_parser import BilingualReply, BilingualStreamParser, parse_bilingual
from Service.dialogue.prompt_builder import build_dialogue_prompt
from Service.memory.service import MemoryService
from Loader.persona_loader import load_persona_system_prompt
from Service.agent.tools import web_search


class DialogueService:
    def __init__(self, config: RuntimeConfig) -> None:
        self.config = config
        self.system_prompt = load_persona_system_prompt(config)
        self.memory_service = MemoryService(config)
        self.clients = build_openai_compat_clients(config)

    def _build_prompt_and_messages(
        self, user_prompt: str, vision_context: str = "", audio_context: str = ""
    ) -> tuple:
        mem_ctx = self.memory_service.get_memory_context(user_prompt)
        prompt = build_dialogue_prompt(
            config=self.config,
            base_system_prompt=self.system_prompt,
            memory_context=mem_ctx,
            user_prompt=user_prompt,
            vision_context=vision_context,
            audio_context=audio_context,
        )
        return prompt.system_prompt, prompt.messages, prompt.user_payload, prompt.mood

    def reply(self, user_prompt: str, vision_context: str = "", audio_context: str = "") -> str:
        """Legacy API: returns raw model response for backward compatibility."""
        result = self.reply_bilingual(user_prompt, vision_context, audio_context)
        return result.zh_text

    def reply_bilingual(
        self, user_prompt: str, vision_context: str = "", audio_context: str = "", on_consolidated_cb=None
    ) -> BilingualReply:
        """Return parsed bilingual response with separate JA (TTS) and ZH (display)."""
        system_prompt, messages, _user_payload, mood_val = self._build_prompt_and_messages(
            user_prompt, vision_context, audio_context
        )
        response_msg = run_agent_chat_with_tools(
            config=self.config,
            clients=self.clients,
            system_prompt=system_prompt,
            messages=messages,
        )
        content = response_msg.get("content", "")
        reply = parse_bilingual(content)
        reply.mood = mood_val

        if response_msg:
            self.memory_service.consolidate_memory_async(
                user_prompt, reply.ja_text, reply.zh_text, on_consolidated_cb
            )
        return reply

    def reply_bilingual_stream(
        self, user_prompt: str, vision_context: str = "", audio_context: str = "", on_consolidated_cb=None
    ) -> Generator[dict[str, str], None, None]:
        """Stream parsed bilingual response with separate JA (TTS) and ZH (display)."""
        # Keywords indicating the user might want to run agent tools
        tool_keywords = [
            "音量", "声音", "静音", "调大", "调小", "吵",
            "换", "衣服", "皮肤", "立绘", "装扮", "常服", "常装", "服饰", "衣服", "外套",
            "任务", "待办", "todo", "TODO", "清单", "写作业", "跑步",
            "搜索", "上网", "联网", "查一下", "查找", "网络", "网页", "网站", "新闻",
            "最新", "当前", "今天", "现在", "资料", "来源", "链接", "价格", "天气",
        ]
        
        has_tool_intent = any(kw in user_prompt.lower() for kw in tool_keywords)
        
        if has_tool_intent:
            try:
                if self._has_web_search_intent(user_prompt):
                    search_result = web_search(user_prompt, max_results=4)
                    if search_result and not search_result.startswith("Error"):
                        audio_context = f"{audio_context}\n\n[网络搜索结果]\n{search_result}".strip()

                # Execute full agent chat with tool execution loops
                reply = self.reply_bilingual(user_prompt, vision_context, audio_context, on_consolidated_cb)
                if reply.mood:
                    yield {"type": "mood", "text": reply.mood}
                if reply.ja_text:
                    yield {"type": "ja_sentence", "text": reply.ja_text}
                
                # Simulate typewriter stream chunk-by-chunk for the GUI bubble
                zh_clean = reply.zh_text
                chunk_size = 2
                for i in range(0, len(zh_clean), chunk_size):
                    yield {"type": "zh_token", "text": zh_clean[i:i+chunk_size]}
                return
            except Exception as e:
                print(f"[Tools Fallback Warning] Agent execution failed: {e}. Falling back to standard stream.")

        # Standard streaming path
        system_prompt, messages, _user_payload, mood_val = self._build_prompt_and_messages(
            user_prompt, vision_context, audio_context
        )

        parser = BilingualStreamParser()
        for chunk in stream_agent_chat(
            config=self.config,
            clients=self.clients,
            system_prompt=system_prompt,
            messages=messages,
        ):
            for item in parser.add_chunk(chunk):
                yield item

        for item in parser.finalize():
            yield item

        # Trigger memory consolidation asynchronously in background
        self.memory_service.consolidate_memory_async(
            user_prompt, parser.ja_text, parser.zh_text, on_consolidated_cb
        )

    @staticmethod
    def _has_web_search_intent(user_prompt: str) -> bool:
        lowered = user_prompt.lower()
        return any(
            kw in lowered
            for kw in (
                "搜索", "上网", "联网", "查一下", "查找", "网络", "网页", "网站",
                "新闻", "最新", "当前", "今天", "现在", "资料", "来源", "链接",
                "价格", "天气", "search", "web", "internet", "latest", "news",
            )
        )
