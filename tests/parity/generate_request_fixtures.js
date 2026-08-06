#!/usr/bin/env node

// Reproduces the pure preparation portion of util/request.js with a fixed
// clock and sanitized session. axios.getUri performs the reference query
// encoding but no HTTP request is sent.
const fs = require('node:fs');
const path = require('node:path');

const root = path.resolve(__dirname, '../..');
const reference = path.join(root, ' 参考/KuGouMusicApi-1.6.0');
const axios = require(path.join(reference, 'node_modules/axios/dist/node/axios.cjs'));
const { signatureAndroidParams } = require(path.join(reference, 'util/helper'));

const clock = 1700000000;
const session = {
  dfid: 'fixture-dfid',
  KUGOU_API_MID: '308741372901437977228425563242293240765',
  token: 'fixture-token',
  userid: 42,
};

function prepare({ platform, method, baseURL = 'https://gateway.kugou.com', url, params, data, headers = {} }) {
  process.env.platform = platform;
  const defaults = {
    dfid: session.dfid,
    mid: `${session.KUGOU_API_MID}`,
    uuid: '-',
    appid: platform === 'lite' ? 3116 : 1005,
    clientver: platform === 'lite' ? 11440 : 20489,
    clienttime: clock,
    token: session.token,
    userid: session.userid,
  };
  const query = Object.assign({}, defaults, params);
  const serializedBody = Buffer.isBuffer(data) ? data : typeof data === 'object' ? JSON.stringify(data) : data || '';
  query.signature = signatureAndroidParams(query, serializedBody);
  return {
    method,
    url: axios.getUri({ baseURL, url, params: query }),
    body_utf8: typeof serializedBody === 'string' ? serializedBody : serializedBody.toString('utf8'),
    headers: {
      'user-agent': 'Android15-1070-11083-46-0-DiscoveryDRADProtocol-wifi',
      dfid: session.dfid,
      clienttime: String(clock),
      mid: session.KUGOU_API_MID,
      ...headers,
    },
  };
}

function vectors(platform) {
  return {
    server_now: prepare({
      platform,
      method: 'POST',
      url: '/v1/server_now',
      params: { plat: 3 },
      data: { token: session.token, userid: session.userid },
      headers: { 'x-router': 'usercenter.kugou.com' },
    }),
    search: prepare({
      platform,
      method: 'GET',
      url: '/v3/search/song',
      params: {
        albumhide: 0,
        iscorrection: 1,
        keyword: '海阔 天空',
        nocollect: 0,
        page: 2,
        pagesize: 20,
        platform: 'AndroidFilter',
      },
      headers: { 'x-router': 'complexsearch.kugou.com' },
    }),
    lyric: prepare({
      platform,
      method: 'GET',
      baseURL: 'https://lyrics.kugou.com',
      url: '/download',
      params: {
        ver: 1,
        client: 'android',
        id: 'fixture-id',
        accesskey: 'fixture-access-key',
        fmt: 'krc',
        charset: 'utf8',
      },
    }),
  };
}

const fixture = {
  source: 'KuGouMusicApi-1.6.0',
  clock_seconds: clock,
  session: {
    token: session.token,
    user_id: session.userid,
    dfid: session.dfid,
    mid: session.KUGOU_API_MID,
    guid: 'fixture-guid',
    dev: 'FIXTUREDEV',
    mac: '02:00:00:00:00:00',
  },
  standard: vectors('standard'),
  lite: vectors('lite'),
};

const serialized = `${JSON.stringify(fixture, null, 2)}\n`;
if (process.argv.includes('--write')) {
  const destination = path.join(root, 'tests/fixtures/requests.json');
  fs.mkdirSync(path.dirname(destination), { recursive: true });
  fs.writeFileSync(destination, serialized);
  console.log(`wrote ${destination}`);
} else {
  process.stdout.write(serialized);
}
