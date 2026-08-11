#!/usr/bin/env node

// Reproduces the pure preparation portion of util/request.js with a fixed
// clock and sanitized session. axios.getUri performs the reference query
// encoding but no HTTP request is sent.
const fs = require('node:fs');
const path = require('node:path');

const root = path.resolve(__dirname, '../..');
const reference = path.join(root, ' 参考/KuGouMusicApi-1.6.0');
const axios = require(path.join(reference, 'node_modules/axios/dist/node/axios.cjs'));
const { signatureAndroidParams, signatureWebParams } = require(path.join(reference, 'util/helper'));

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

function preparePublicSearch() {
  return {
    method: 'GET',
    url: axios.getUri({
      baseURL: 'https://songsearch.kugou.com',
      url: '/song_search_v2',
      params: {
        keyword: '海阔 天空',
        page: 2,
        pagesize: 20,
        userid: -1,
        clientver: '',
        platform: 'WebFilter',
        filter: 2,
        iscorrection: 1,
        privilege_filter: 0,
      },
    }),
    body_utf8: '',
    headers: {
      'user-agent': 'Android15-1070-11083-46-0-DiscoveryDRADProtocol-wifi',
    },
  };
}

function prepareWeb({ platform, url, params }) {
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
  query.signature = signatureWebParams(query);
  return {
    method: 'GET',
    url: axios.getUri({ baseURL: 'https://login-user.kugou.com', url, params: query }),
    body_utf8: '',
    headers: {
      'user-agent': 'Android15-1070-11083-46-0-DiscoveryDRADProtocol-wifi',
      dfid: session.dfid,
      clienttime: String(clock),
      mid: session.KUGOU_API_MID,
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
    search: preparePublicSearch(),
    login_qr_key: prepareWeb({
      platform,
      url: '/v2/qrcode',
      params: {
        appid: 1001,
        type: 1,
        plat: 4,
        qrcode_txt: `https://h5.kugou.com/apps/loginQRCode/html/index.html?appid=${platform === 'lite' ? 3116 : 1005}&`,
        srcappid: 2919,
      },
    }),
    login_qr_check: prepareWeb({
      platform,
      url: '/v2/get_userinfo_qrcode',
      params: {
        plat: 4,
        appid: platform === 'lite' ? 3116 : 1005,
        srcappid: 2919,
        qrcode: 'fixture-qr-key',
      },
    }),
    user_vip_detail: prepare({
      platform,
      method: 'GET',
      baseURL: 'https://kugouvip.kugou.com',
      url: '/v1/get_union_vip',
      params: { busi_type: 'concept' },
    }),
    user_playlist: prepare({
      platform,
      method: 'POST',
      url: '/v7/get_all_list',
      params: { plat: 1, userid: session.userid, token: session.token },
      data: {
        userid: session.userid,
        token: session.token,
        total_ver: 979,
        type: 2,
        page: 2,
        pagesize: 20,
      },
      headers: { 'x-router': 'cloudlist.service.kugou.com' },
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
