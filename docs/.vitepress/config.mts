import { defineConfig } from 'vitepress'

export default defineConfig({
  title: 'Laravel Rust Multitenancy',
  description: 'Automatic multi-tenancy for Laravel Rust. Community package, not affiliated with Laravel.',
  base: '/laravel-rust-multitenancy/',
  cleanUrls: true,
  lastUpdated: true,
  head: [['link', { rel: 'icon', type: 'image/svg+xml', href: '/laravel-rust-multitenancy/logo.svg' }]],
  themeConfig: {
    logo: '/logo.svg',
    siteTitle: 'rust-multitenancy',
    nav: [
      { text: 'Guide', link: '/guide/introduction' },
      { text: 'Configuration', link: '/guide/configuration' },
      { text: 'Laravel Go version', link: 'https://yousefkadah.github.io/laravel-go-multitenancy/' },
      { text: 'v0.1.0', items: [{ text: 'Changelog', link: '/guide/roadmap' }, { text: 'crates.io', link: 'https://crates.io/crates/laravel-rust-multitenancy' }] },
    ],
    sidebar: [
      {
        text: 'Getting started',
        items: [
          { text: 'Introduction', link: '/guide/introduction' },
          { text: 'Installation', link: '/guide/installation' },
          { text: 'Quickstart', link: '/guide/quickstart' },
        ],
      },
      {
        text: 'The basics',
        items: [
          { text: 'Tenants & domains', link: '/guide/tenants' },
          { text: 'Identification', link: '/guide/identification' },
          { text: 'Routes: central vs tenant', link: '/guide/routes' },
        ],
      },
      {
        text: 'Automatic mode',
        items: [
          { text: "What's automatic", link: '/guide/automatic' },
          { text: 'Bootstrappers', link: '/guide/bootstrappers' },
        ],
      },
      {
        text: 'Database',
        items: [
          { text: 'Multi-database tenancy', link: '/guide/database' },
          { text: 'Tenant migrations & seeders', link: '/guide/migrations' },
        ],
      },
      { text: 'Single-database tenancy', items: [{ text: 'BelongsToTenant', link: '/guide/single-database' }] },
      { text: 'Lifecycle & events', items: [{ text: 'Lifecycle & events', link: '/guide/events' }] },
      { text: 'Console commands', items: [{ text: 'Commands', link: '/guide/commands' }] },
      { text: 'Features', items: [{ text: 'Maintenance, pending, assets, impersonation…', link: '/guide/features' }] },
      { text: 'Testing', items: [{ text: 'Testing', link: '/guide/testing' }] },
      {
        text: 'Reference',
        items: [
          { text: 'Configuration reference', link: '/guide/configuration' },
          { text: 'Architecture & extending', link: '/guide/architecture' },
          { text: 'Comparison with stancl/tenancy', link: '/guide/comparison' },
          { text: 'Roadmap & changelog', link: '/guide/roadmap' },
        ],
      },
    ],
    socialLinks: [{ icon: 'github', link: 'https://github.com/yousefkadah/laravel-rust-multitenancy' }],
    editLink: {
      pattern: 'https://github.com/yousefkadah/laravel-rust-multitenancy/edit/main/docs/:path',
    },
    search: { provider: 'local' },
    footer: {
      message: 'Community package — not affiliated with or endorsed by Laravel. Released under the MIT License.',
      copyright: 'Copyright © 2026 Yousef Kadah',
    },
  },
})
