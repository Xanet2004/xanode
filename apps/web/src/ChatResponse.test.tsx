import { renderToStaticMarkup } from 'react-dom/server';
import { expect, it } from 'vitest';
import { ChatMarkdown } from './ChatResponse';

it('renders basic Markdown and excludes untrusted external content', () => {
  const html = renderToStaticMarkup(<ChatMarkdown text={'# Heading\n**bold**\n- list\n\n`inline`\n\n```rs\nlet value = 1;\n```\n![image](https://example.com/tracker.png)\n[local](file:///private.txt)\n[docs](https://example.com/docs)\n<script>unsafe</script>'}/>);
  expect(html).toContain('<h1>Heading</h1>');
  expect(html).toContain('<strong>bold</strong>');
  expect(html).toContain('<li>list</li>');
  expect(html).toContain('<code>inline</code>');
  expect(html).toContain('Copy code');
  expect(html).toContain('https://example.com/docs');
  expect(html).not.toContain('tracker.png');
  expect(html).not.toContain('file:///');
  expect(html).not.toContain('<script>');
});

it('highlights supported fenced code while escaping markup', () => {
  const html = renderToStaticMarkup(<ChatMarkdown text={'```rust\nlet value = "<script>";\n```'}/>);
  expect(html).toContain('hljs-keyword');
  expect(html).toContain('&lt;script&gt;');
  expect(html).not.toContain('<script>');
});
