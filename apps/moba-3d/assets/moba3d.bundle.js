(() => {
  // apps/moba-3d/vendor/three.module.min.js
  var Kd = 0;
  var Qh = 1;
  var Qd = 2;
  var jh = 1;
  var jd = 2;
  var Cn = 3;
  var Hn = 0;
  var Ve = 1;
  var Rn = 2;
  var Xn = 0;
  var Ii = 1;
  var tu = 2;
  var eu = 3;
  var nu = 4;
  var tf = 5;
  var si = 100;
  var ef = 101;
  var nf = 102;
  var sf = 103;
  var rf = 104;
  var af = 200;
  var of = 201;
  var lf = 202;
  var cf = 203;
  var Ha = 204;
  var Ga = 205;
  var hf = 206;
  var uf = 207;
  var df = 208;
  var ff = 209;
  var pf = 210;
  var mf = 211;
  var gf = 212;
  var _f = 213;
  var xf = 214;
  var sl = 0;
  var rl = 1;
  var al = 2;
  var Pi = 3;
  var ol = 4;
  var ll = 5;
  var cl = 6;
  var hl = 7;
  var kr = 0;
  var vf = 1;
  var yf = 2;
  var qn = 0;
  var Mf = 1;
  var Sf = 2;
  var bf = 3;
  var Ef = 4;
  var Tf = 5;
  var Af = 6;
  var wf = 7;
  var ul = 300;
  var Yn = 301;
  var ci = 302;
  var Vr = 303;
  var Hr = 304;
  var Ps = 306;
  var rr = 1000;
  var an = 1001;
  var ar = 1002;
  var Re = 1003;
  var iu = 1004;
  var Ls = 1005;
  var Se = 1006;
  var Gr = 1007;
  var In = 1008;
  var xn = 1009;
  var su = 1010;
  var ru = 1011;
  var Ds = 1012;
  var dl = 1013;
  var Zn = 1014;
  var qe = 1015;
  var Us = 1016;
  var fl = 1017;
  var pl = 1018;
  var Ns = 1020;
  var au = 35902;
  var ou = 1021;
  var lu = 1022;
  var ke = 1023;
  var _s = 1026;
  var Fs = 1027;
  var ml = 1028;
  var Wr = 1029;
  var cu = 1030;
  var gl = 1031;
  var _l = 1033;
  var Xr = 33776;
  var qr = 33777;
  var Yr = 33778;
  var Zr = 33779;
  var xl = 35840;
  var vl = 35841;
  var yl = 35842;
  var Ml = 35843;
  var Sl = 36196;
  var bl = 37492;
  var El = 37496;
  var Tl = 37808;
  var Al = 37809;
  var wl = 37810;
  var Cl = 37811;
  var Rl = 37812;
  var Il = 37813;
  var Pl = 37814;
  var Ll = 37815;
  var Dl = 37816;
  var Ul = 37817;
  var Nl = 37818;
  var Fl = 37819;
  var Ol = 37820;
  var Bl = 37821;
  var Jr = 36492;
  var zl = 36494;
  var kl = 36495;
  var hu = 36283;
  var Vl = 36284;
  var Hl = 36285;
  var Gl = 36286;
  var Rf = 2200;
  var If = 2201;
  var Pf = 2202;
  var or = 2300;
  var Wa = 2301;
  var Va = 2302;
  var Ai = 2400;
  var wi = 2401;
  var lr = 2402;
  var Wl = 2500;
  var uu = 2501;
  var Lf = 3200;
  var Df = 3201;
  var hi = 0;
  var Uf = 1;
  var Jn = "";
  var Xe = "srgb";
  var Li = "srgb-linear";
  var cr = "linear";
  var ae = "srgb";
  var Ti = 7680;
  var Oc = 519;
  var Nf = 512;
  var Ff = 513;
  var Of = 514;
  var du = 515;
  var Bf = 516;
  var zf = 517;
  var kf = 518;
  var Vf = 519;
  var hr = 35044;
  var fu = "300 es";
  var on = 2000;
  var ur = 2001;
  var cn = class {
    addEventListener(t, e) {
      this._listeners === undefined && (this._listeners = {});
      let n = this._listeners;
      n[t] === undefined && (n[t] = []), n[t].indexOf(e) === -1 && n[t].push(e);
    }
    hasEventListener(t, e) {
      let n = this._listeners;
      return n === undefined ? false : n[t] !== undefined && n[t].indexOf(e) !== -1;
    }
    removeEventListener(t, e) {
      let n = this._listeners;
      if (n === undefined)
        return;
      let i = n[t];
      if (i !== undefined) {
        let r = i.indexOf(e);
        r !== -1 && i.splice(r, 1);
      }
    }
    dispatchEvent(t) {
      let e = this._listeners;
      if (e === undefined)
        return;
      let n = e[t.type];
      if (n !== undefined) {
        t.target = this;
        let i = n.slice(0);
        for (let r = 0, a = i.length;r < a; r++)
          i[r].call(this, t);
        t.target = null;
      }
    }
  };
  var Pe = ["00", "01", "02", "03", "04", "05", "06", "07", "08", "09", "0a", "0b", "0c", "0d", "0e", "0f", "10", "11", "12", "13", "14", "15", "16", "17", "18", "19", "1a", "1b", "1c", "1d", "1e", "1f", "20", "21", "22", "23", "24", "25", "26", "27", "28", "29", "2a", "2b", "2c", "2d", "2e", "2f", "30", "31", "32", "33", "34", "35", "36", "37", "38", "39", "3a", "3b", "3c", "3d", "3e", "3f", "40", "41", "42", "43", "44", "45", "46", "47", "48", "49", "4a", "4b", "4c", "4d", "4e", "4f", "50", "51", "52", "53", "54", "55", "56", "57", "58", "59", "5a", "5b", "5c", "5d", "5e", "5f", "60", "61", "62", "63", "64", "65", "66", "67", "68", "69", "6a", "6b", "6c", "6d", "6e", "6f", "70", "71", "72", "73", "74", "75", "76", "77", "78", "79", "7a", "7b", "7c", "7d", "7e", "7f", "80", "81", "82", "83", "84", "85", "86", "87", "88", "89", "8a", "8b", "8c", "8d", "8e", "8f", "90", "91", "92", "93", "94", "95", "96", "97", "98", "99", "9a", "9b", "9c", "9d", "9e", "9f", "a0", "a1", "a2", "a3", "a4", "a5", "a6", "a7", "a8", "a9", "aa", "ab", "ac", "ad", "ae", "af", "b0", "b1", "b2", "b3", "b4", "b5", "b6", "b7", "b8", "b9", "ba", "bb", "bc", "bd", "be", "bf", "c0", "c1", "c2", "c3", "c4", "c5", "c6", "c7", "c8", "c9", "ca", "cb", "cc", "cd", "ce", "cf", "d0", "d1", "d2", "d3", "d4", "d5", "d6", "d7", "d8", "d9", "da", "db", "dc", "dd", "de", "df", "e0", "e1", "e2", "e3", "e4", "e5", "e6", "e7", "e8", "e9", "ea", "eb", "ec", "ed", "ee", "ef", "f0", "f1", "f2", "f3", "f4", "f5", "f6", "f7", "f8", "f9", "fa", "fb", "fc", "fd", "fe", "ff"];
  var Ri = Math.PI / 180;
  var Di = 180 / Math.PI;
  function Qe() {
    let s = Math.random() * 4294967295 | 0, t = Math.random() * 4294967295 | 0, e = Math.random() * 4294967295 | 0, n = Math.random() * 4294967295 | 0;
    return (Pe[s & 255] + Pe[s >> 8 & 255] + Pe[s >> 16 & 255] + Pe[s >> 24 & 255] + "-" + Pe[t & 255] + Pe[t >> 8 & 255] + "-" + Pe[t >> 16 & 15 | 64] + Pe[t >> 24 & 255] + "-" + Pe[e & 63 | 128] + Pe[e >> 8 & 255] + "-" + Pe[e >> 16 & 255] + Pe[e >> 24 & 255] + Pe[n & 255] + Pe[n >> 8 & 255] + Pe[n >> 16 & 255] + Pe[n >> 24 & 255]).toLowerCase();
  }
  function kt(s, t, e) {
    return Math.max(t, Math.min(e, s));
  }
  function pu(s, t) {
    return (s % t + t) % t;
  }
  function nr(s, t, e) {
    return (1 - e) * s + e * t;
  }
  function ze(s, t) {
    switch (t.constructor) {
      case Float32Array:
        return s;
      case Uint32Array:
        return s / 4294967295;
      case Uint16Array:
        return s / 65535;
      case Uint8Array:
        return s / 255;
      case Int32Array:
        return Math.max(s / 2147483647, -1);
      case Int16Array:
        return Math.max(s / 32767, -1);
      case Int8Array:
        return Math.max(s / 127, -1);
      default:
        throw new Error("Invalid component type.");
    }
  }
  function Xt(s, t) {
    switch (t.constructor) {
      case Float32Array:
        return s;
      case Uint32Array:
        return Math.round(s * 4294967295);
      case Uint16Array:
        return Math.round(s * 65535);
      case Uint8Array:
        return Math.round(s * 255);
      case Int32Array:
        return Math.round(s * 2147483647);
      case Int16Array:
        return Math.round(s * 32767);
      case Int8Array:
        return Math.round(s * 127);
      default:
        throw new Error("Invalid component type.");
    }
  }
  var $ = class s {
    constructor(t = 0, e = 0) {
      s.prototype.isVector2 = true, this.x = t, this.y = e;
    }
    get width() {
      return this.x;
    }
    set width(t) {
      this.x = t;
    }
    get height() {
      return this.y;
    }
    set height(t) {
      this.y = t;
    }
    set(t, e) {
      return this.x = t, this.y = e, this;
    }
    setScalar(t) {
      return this.x = t, this.y = t, this;
    }
    setX(t) {
      return this.x = t, this;
    }
    setY(t) {
      return this.y = t, this;
    }
    setComponent(t, e) {
      switch (t) {
        case 0:
          this.x = e;
          break;
        case 1:
          this.y = e;
          break;
        default:
          throw new Error("index is out of range: " + t);
      }
      return this;
    }
    getComponent(t) {
      switch (t) {
        case 0:
          return this.x;
        case 1:
          return this.y;
        default:
          throw new Error("index is out of range: " + t);
      }
    }
    clone() {
      return new this.constructor(this.x, this.y);
    }
    copy(t) {
      return this.x = t.x, this.y = t.y, this;
    }
    add(t) {
      return this.x += t.x, this.y += t.y, this;
    }
    addScalar(t) {
      return this.x += t, this.y += t, this;
    }
    addVectors(t, e) {
      return this.x = t.x + e.x, this.y = t.y + e.y, this;
    }
    addScaledVector(t, e) {
      return this.x += t.x * e, this.y += t.y * e, this;
    }
    sub(t) {
      return this.x -= t.x, this.y -= t.y, this;
    }
    subScalar(t) {
      return this.x -= t, this.y -= t, this;
    }
    subVectors(t, e) {
      return this.x = t.x - e.x, this.y = t.y - e.y, this;
    }
    multiply(t) {
      return this.x *= t.x, this.y *= t.y, this;
    }
    multiplyScalar(t) {
      return this.x *= t, this.y *= t, this;
    }
    divide(t) {
      return this.x /= t.x, this.y /= t.y, this;
    }
    divideScalar(t) {
      return this.multiplyScalar(1 / t);
    }
    applyMatrix3(t) {
      let e = this.x, n = this.y, i = t.elements;
      return this.x = i[0] * e + i[3] * n + i[6], this.y = i[1] * e + i[4] * n + i[7], this;
    }
    min(t) {
      return this.x = Math.min(this.x, t.x), this.y = Math.min(this.y, t.y), this;
    }
    max(t) {
      return this.x = Math.max(this.x, t.x), this.y = Math.max(this.y, t.y), this;
    }
    clamp(t, e) {
      return this.x = kt(this.x, t.x, e.x), this.y = kt(this.y, t.y, e.y), this;
    }
    clampScalar(t, e) {
      return this.x = kt(this.x, t, e), this.y = kt(this.y, t, e), this;
    }
    clampLength(t, e) {
      let n = this.length();
      return this.divideScalar(n || 1).multiplyScalar(kt(n, t, e));
    }
    floor() {
      return this.x = Math.floor(this.x), this.y = Math.floor(this.y), this;
    }
    ceil() {
      return this.x = Math.ceil(this.x), this.y = Math.ceil(this.y), this;
    }
    round() {
      return this.x = Math.round(this.x), this.y = Math.round(this.y), this;
    }
    roundToZero() {
      return this.x = Math.trunc(this.x), this.y = Math.trunc(this.y), this;
    }
    negate() {
      return this.x = -this.x, this.y = -this.y, this;
    }
    dot(t) {
      return this.x * t.x + this.y * t.y;
    }
    cross(t) {
      return this.x * t.y - this.y * t.x;
    }
    lengthSq() {
      return this.x * this.x + this.y * this.y;
    }
    length() {
      return Math.sqrt(this.x * this.x + this.y * this.y);
    }
    manhattanLength() {
      return Math.abs(this.x) + Math.abs(this.y);
    }
    normalize() {
      return this.divideScalar(this.length() || 1);
    }
    angle() {
      return Math.atan2(-this.y, -this.x) + Math.PI;
    }
    angleTo(t) {
      let e = Math.sqrt(this.lengthSq() * t.lengthSq());
      if (e === 0)
        return Math.PI / 2;
      let n = this.dot(t) / e;
      return Math.acos(kt(n, -1, 1));
    }
    distanceTo(t) {
      return Math.sqrt(this.distanceToSquared(t));
    }
    distanceToSquared(t) {
      let e = this.x - t.x, n = this.y - t.y;
      return e * e + n * n;
    }
    manhattanDistanceTo(t) {
      return Math.abs(this.x - t.x) + Math.abs(this.y - t.y);
    }
    setLength(t) {
      return this.normalize().multiplyScalar(t);
    }
    lerp(t, e) {
      return this.x += (t.x - this.x) * e, this.y += (t.y - this.y) * e, this;
    }
    lerpVectors(t, e, n) {
      return this.x = t.x + (e.x - t.x) * n, this.y = t.y + (e.y - t.y) * n, this;
    }
    equals(t) {
      return t.x === this.x && t.y === this.y;
    }
    fromArray(t, e = 0) {
      return this.x = t[e], this.y = t[e + 1], this;
    }
    toArray(t = [], e = 0) {
      return t[e] = this.x, t[e + 1] = this.y, t;
    }
    fromBufferAttribute(t, e) {
      return this.x = t.getX(e), this.y = t.getY(e), this;
    }
    rotateAround(t, e) {
      let n = Math.cos(e), i = Math.sin(e), r = this.x - t.x, a = this.y - t.y;
      return this.x = r * n - a * i + t.x, this.y = r * i + a * n + t.y, this;
    }
    random() {
      return this.x = Math.random(), this.y = Math.random(), this;
    }
    *[Symbol.iterator]() {
      yield this.x, yield this.y;
    }
  };
  var Ue = class {
    constructor(t = 0, e = 0, n = 0, i = 1) {
      this.isQuaternion = true, this._x = t, this._y = e, this._z = n, this._w = i;
    }
    static slerpFlat(t, e, n, i, r, a, o) {
      let l = n[i + 0], c = n[i + 1], h = n[i + 2], u = n[i + 3], d = r[a + 0], f = r[a + 1], m = r[a + 2], _ = r[a + 3];
      if (o === 0) {
        t[e + 0] = l, t[e + 1] = c, t[e + 2] = h, t[e + 3] = u;
        return;
      }
      if (o === 1) {
        t[e + 0] = d, t[e + 1] = f, t[e + 2] = m, t[e + 3] = _;
        return;
      }
      if (u !== _ || l !== d || c !== f || h !== m) {
        let g = 1 - o, p = l * d + c * f + h * m + u * _, y = p >= 0 ? 1 : -1, v = 1 - p * p;
        if (v > Number.EPSILON) {
          let R = Math.sqrt(v), T = Math.atan2(R, p * y);
          g = Math.sin(g * T) / R, o = Math.sin(o * T) / R;
        }
        let x = o * y;
        if (l = l * g + d * x, c = c * g + f * x, h = h * g + m * x, u = u * g + _ * x, g === 1 - o) {
          let R = 1 / Math.sqrt(l * l + c * c + h * h + u * u);
          l *= R, c *= R, h *= R, u *= R;
        }
      }
      t[e] = l, t[e + 1] = c, t[e + 2] = h, t[e + 3] = u;
    }
    static multiplyQuaternionsFlat(t, e, n, i, r, a) {
      let o = n[i], l = n[i + 1], c = n[i + 2], h = n[i + 3], u = r[a], d = r[a + 1], f = r[a + 2], m = r[a + 3];
      return t[e] = o * m + h * u + l * f - c * d, t[e + 1] = l * m + h * d + c * u - o * f, t[e + 2] = c * m + h * f + o * d - l * u, t[e + 3] = h * m - o * u - l * d - c * f, t;
    }
    get x() {
      return this._x;
    }
    set x(t) {
      this._x = t, this._onChangeCallback();
    }
    get y() {
      return this._y;
    }
    set y(t) {
      this._y = t, this._onChangeCallback();
    }
    get z() {
      return this._z;
    }
    set z(t) {
      this._z = t, this._onChangeCallback();
    }
    get w() {
      return this._w;
    }
    set w(t) {
      this._w = t, this._onChangeCallback();
    }
    set(t, e, n, i) {
      return this._x = t, this._y = e, this._z = n, this._w = i, this._onChangeCallback(), this;
    }
    clone() {
      return new this.constructor(this._x, this._y, this._z, this._w);
    }
    copy(t) {
      return this._x = t.x, this._y = t.y, this._z = t.z, this._w = t.w, this._onChangeCallback(), this;
    }
    setFromEuler(t, e = true) {
      let { _x: n, _y: i, _z: r, _order: a } = t, o = Math.cos, l = Math.sin, c = o(n / 2), h = o(i / 2), u = o(r / 2), d = l(n / 2), f = l(i / 2), m = l(r / 2);
      switch (a) {
        case "XYZ":
          this._x = d * h * u + c * f * m, this._y = c * f * u - d * h * m, this._z = c * h * m + d * f * u, this._w = c * h * u - d * f * m;
          break;
        case "YXZ":
          this._x = d * h * u + c * f * m, this._y = c * f * u - d * h * m, this._z = c * h * m - d * f * u, this._w = c * h * u + d * f * m;
          break;
        case "ZXY":
          this._x = d * h * u - c * f * m, this._y = c * f * u + d * h * m, this._z = c * h * m + d * f * u, this._w = c * h * u - d * f * m;
          break;
        case "ZYX":
          this._x = d * h * u - c * f * m, this._y = c * f * u + d * h * m, this._z = c * h * m - d * f * u, this._w = c * h * u + d * f * m;
          break;
        case "YZX":
          this._x = d * h * u + c * f * m, this._y = c * f * u + d * h * m, this._z = c * h * m - d * f * u, this._w = c * h * u - d * f * m;
          break;
        case "XZY":
          this._x = d * h * u - c * f * m, this._y = c * f * u - d * h * m, this._z = c * h * m + d * f * u, this._w = c * h * u + d * f * m;
          break;
        default:
          console.warn("THREE.Quaternion: .setFromEuler() encountered an unknown order: " + a);
      }
      return e === true && this._onChangeCallback(), this;
    }
    setFromAxisAngle(t, e) {
      let n = e / 2, i = Math.sin(n);
      return this._x = t.x * i, this._y = t.y * i, this._z = t.z * i, this._w = Math.cos(n), this._onChangeCallback(), this;
    }
    setFromRotationMatrix(t) {
      let e = t.elements, n = e[0], i = e[4], r = e[8], a = e[1], o = e[5], l = e[9], c = e[2], h = e[6], u = e[10], d = n + o + u;
      if (d > 0) {
        let f = 0.5 / Math.sqrt(d + 1);
        this._w = 0.25 / f, this._x = (h - l) * f, this._y = (r - c) * f, this._z = (a - i) * f;
      } else if (n > o && n > u) {
        let f = 2 * Math.sqrt(1 + n - o - u);
        this._w = (h - l) / f, this._x = 0.25 * f, this._y = (i + a) / f, this._z = (r + c) / f;
      } else if (o > u) {
        let f = 2 * Math.sqrt(1 + o - n - u);
        this._w = (r - c) / f, this._x = (i + a) / f, this._y = 0.25 * f, this._z = (l + h) / f;
      } else {
        let f = 2 * Math.sqrt(1 + u - n - o);
        this._w = (a - i) / f, this._x = (r + c) / f, this._y = (l + h) / f, this._z = 0.25 * f;
      }
      return this._onChangeCallback(), this;
    }
    setFromUnitVectors(t, e) {
      let n = t.dot(e) + 1;
      return n < 0.00000001 ? (n = 0, Math.abs(t.x) > Math.abs(t.z) ? (this._x = -t.y, this._y = t.x, this._z = 0, this._w = n) : (this._x = 0, this._y = -t.z, this._z = t.y, this._w = n)) : (this._x = t.y * e.z - t.z * e.y, this._y = t.z * e.x - t.x * e.z, this._z = t.x * e.y - t.y * e.x, this._w = n), this.normalize();
    }
    angleTo(t) {
      return 2 * Math.acos(Math.abs(kt(this.dot(t), -1, 1)));
    }
    rotateTowards(t, e) {
      let n = this.angleTo(t);
      if (n === 0)
        return this;
      let i = Math.min(1, e / n);
      return this.slerp(t, i), this;
    }
    identity() {
      return this.set(0, 0, 0, 1);
    }
    invert() {
      return this.conjugate();
    }
    conjugate() {
      return this._x *= -1, this._y *= -1, this._z *= -1, this._onChangeCallback(), this;
    }
    dot(t) {
      return this._x * t._x + this._y * t._y + this._z * t._z + this._w * t._w;
    }
    lengthSq() {
      return this._x * this._x + this._y * this._y + this._z * this._z + this._w * this._w;
    }
    length() {
      return Math.sqrt(this._x * this._x + this._y * this._y + this._z * this._z + this._w * this._w);
    }
    normalize() {
      let t = this.length();
      return t === 0 ? (this._x = 0, this._y = 0, this._z = 0, this._w = 1) : (t = 1 / t, this._x = this._x * t, this._y = this._y * t, this._z = this._z * t, this._w = this._w * t), this._onChangeCallback(), this;
    }
    multiply(t) {
      return this.multiplyQuaternions(this, t);
    }
    premultiply(t) {
      return this.multiplyQuaternions(t, this);
    }
    multiplyQuaternions(t, e) {
      let { _x: n, _y: i, _z: r, _w: a } = t, o = e._x, l = e._y, c = e._z, h = e._w;
      return this._x = n * h + a * o + i * c - r * l, this._y = i * h + a * l + r * o - n * c, this._z = r * h + a * c + n * l - i * o, this._w = a * h - n * o - i * l - r * c, this._onChangeCallback(), this;
    }
    slerp(t, e) {
      if (e === 0)
        return this;
      if (e === 1)
        return this.copy(t);
      let n = this._x, i = this._y, r = this._z, a = this._w, o = a * t._w + n * t._x + i * t._y + r * t._z;
      if (o < 0 ? (this._w = -t._w, this._x = -t._x, this._y = -t._y, this._z = -t._z, o = -o) : this.copy(t), o >= 1)
        return this._w = a, this._x = n, this._y = i, this._z = r, this;
      let l = 1 - o * o;
      if (l <= Number.EPSILON) {
        let f = 1 - e;
        return this._w = f * a + e * this._w, this._x = f * n + e * this._x, this._y = f * i + e * this._y, this._z = f * r + e * this._z, this.normalize(), this;
      }
      let c = Math.sqrt(l), h = Math.atan2(c, o), u = Math.sin((1 - e) * h) / c, d = Math.sin(e * h) / c;
      return this._w = a * u + this._w * d, this._x = n * u + this._x * d, this._y = i * u + this._y * d, this._z = r * u + this._z * d, this._onChangeCallback(), this;
    }
    slerpQuaternions(t, e, n) {
      return this.copy(t).slerp(e, n);
    }
    random() {
      let t = 2 * Math.PI * Math.random(), e = 2 * Math.PI * Math.random(), n = Math.random(), i = Math.sqrt(1 - n), r = Math.sqrt(n);
      return this.set(i * Math.sin(t), i * Math.cos(t), r * Math.sin(e), r * Math.cos(e));
    }
    equals(t) {
      return t._x === this._x && t._y === this._y && t._z === this._z && t._w === this._w;
    }
    fromArray(t, e = 0) {
      return this._x = t[e], this._y = t[e + 1], this._z = t[e + 2], this._w = t[e + 3], this._onChangeCallback(), this;
    }
    toArray(t = [], e = 0) {
      return t[e] = this._x, t[e + 1] = this._y, t[e + 2] = this._z, t[e + 3] = this._w, t;
    }
    fromBufferAttribute(t, e) {
      return this._x = t.getX(e), this._y = t.getY(e), this._z = t.getZ(e), this._w = t.getW(e), this._onChangeCallback(), this;
    }
    toJSON() {
      return this.toArray();
    }
    _onChange(t) {
      return this._onChangeCallback = t, this;
    }
    _onChangeCallback() {}
    *[Symbol.iterator]() {
      yield this._x, yield this._y, yield this._z, yield this._w;
    }
  };
  var w = class s2 {
    constructor(t = 0, e = 0, n = 0) {
      s2.prototype.isVector3 = true, this.x = t, this.y = e, this.z = n;
    }
    set(t, e, n) {
      return n === undefined && (n = this.z), this.x = t, this.y = e, this.z = n, this;
    }
    setScalar(t) {
      return this.x = t, this.y = t, this.z = t, this;
    }
    setX(t) {
      return this.x = t, this;
    }
    setY(t) {
      return this.y = t, this;
    }
    setZ(t) {
      return this.z = t, this;
    }
    setComponent(t, e) {
      switch (t) {
        case 0:
          this.x = e;
          break;
        case 1:
          this.y = e;
          break;
        case 2:
          this.z = e;
          break;
        default:
          throw new Error("index is out of range: " + t);
      }
      return this;
    }
    getComponent(t) {
      switch (t) {
        case 0:
          return this.x;
        case 1:
          return this.y;
        case 2:
          return this.z;
        default:
          throw new Error("index is out of range: " + t);
      }
    }
    clone() {
      return new this.constructor(this.x, this.y, this.z);
    }
    copy(t) {
      return this.x = t.x, this.y = t.y, this.z = t.z, this;
    }
    add(t) {
      return this.x += t.x, this.y += t.y, this.z += t.z, this;
    }
    addScalar(t) {
      return this.x += t, this.y += t, this.z += t, this;
    }
    addVectors(t, e) {
      return this.x = t.x + e.x, this.y = t.y + e.y, this.z = t.z + e.z, this;
    }
    addScaledVector(t, e) {
      return this.x += t.x * e, this.y += t.y * e, this.z += t.z * e, this;
    }
    sub(t) {
      return this.x -= t.x, this.y -= t.y, this.z -= t.z, this;
    }
    subScalar(t) {
      return this.x -= t, this.y -= t, this.z -= t, this;
    }
    subVectors(t, e) {
      return this.x = t.x - e.x, this.y = t.y - e.y, this.z = t.z - e.z, this;
    }
    multiply(t) {
      return this.x *= t.x, this.y *= t.y, this.z *= t.z, this;
    }
    multiplyScalar(t) {
      return this.x *= t, this.y *= t, this.z *= t, this;
    }
    multiplyVectors(t, e) {
      return this.x = t.x * e.x, this.y = t.y * e.y, this.z = t.z * e.z, this;
    }
    applyEuler(t) {
      return this.applyQuaternion(Wu.setFromEuler(t));
    }
    applyAxisAngle(t, e) {
      return this.applyQuaternion(Wu.setFromAxisAngle(t, e));
    }
    applyMatrix3(t) {
      let e = this.x, n = this.y, i = this.z, r = t.elements;
      return this.x = r[0] * e + r[3] * n + r[6] * i, this.y = r[1] * e + r[4] * n + r[7] * i, this.z = r[2] * e + r[5] * n + r[8] * i, this;
    }
    applyNormalMatrix(t) {
      return this.applyMatrix3(t).normalize();
    }
    applyMatrix4(t) {
      let e = this.x, n = this.y, i = this.z, r = t.elements, a = 1 / (r[3] * e + r[7] * n + r[11] * i + r[15]);
      return this.x = (r[0] * e + r[4] * n + r[8] * i + r[12]) * a, this.y = (r[1] * e + r[5] * n + r[9] * i + r[13]) * a, this.z = (r[2] * e + r[6] * n + r[10] * i + r[14]) * a, this;
    }
    applyQuaternion(t) {
      let e = this.x, n = this.y, i = this.z, r = t.x, a = t.y, o = t.z, l = t.w, c = 2 * (a * i - o * n), h = 2 * (o * e - r * i), u = 2 * (r * n - a * e);
      return this.x = e + l * c + a * u - o * h, this.y = n + l * h + o * c - r * u, this.z = i + l * u + r * h - a * c, this;
    }
    project(t) {
      return this.applyMatrix4(t.matrixWorldInverse).applyMatrix4(t.projectionMatrix);
    }
    unproject(t) {
      return this.applyMatrix4(t.projectionMatrixInverse).applyMatrix4(t.matrixWorld);
    }
    transformDirection(t) {
      let e = this.x, n = this.y, i = this.z, r = t.elements;
      return this.x = r[0] * e + r[4] * n + r[8] * i, this.y = r[1] * e + r[5] * n + r[9] * i, this.z = r[2] * e + r[6] * n + r[10] * i, this.normalize();
    }
    divide(t) {
      return this.x /= t.x, this.y /= t.y, this.z /= t.z, this;
    }
    divideScalar(t) {
      return this.multiplyScalar(1 / t);
    }
    min(t) {
      return this.x = Math.min(this.x, t.x), this.y = Math.min(this.y, t.y), this.z = Math.min(this.z, t.z), this;
    }
    max(t) {
      return this.x = Math.max(this.x, t.x), this.y = Math.max(this.y, t.y), this.z = Math.max(this.z, t.z), this;
    }
    clamp(t, e) {
      return this.x = kt(this.x, t.x, e.x), this.y = kt(this.y, t.y, e.y), this.z = kt(this.z, t.z, e.z), this;
    }
    clampScalar(t, e) {
      return this.x = kt(this.x, t, e), this.y = kt(this.y, t, e), this.z = kt(this.z, t, e), this;
    }
    clampLength(t, e) {
      let n = this.length();
      return this.divideScalar(n || 1).multiplyScalar(kt(n, t, e));
    }
    floor() {
      return this.x = Math.floor(this.x), this.y = Math.floor(this.y), this.z = Math.floor(this.z), this;
    }
    ceil() {
      return this.x = Math.ceil(this.x), this.y = Math.ceil(this.y), this.z = Math.ceil(this.z), this;
    }
    round() {
      return this.x = Math.round(this.x), this.y = Math.round(this.y), this.z = Math.round(this.z), this;
    }
    roundToZero() {
      return this.x = Math.trunc(this.x), this.y = Math.trunc(this.y), this.z = Math.trunc(this.z), this;
    }
    negate() {
      return this.x = -this.x, this.y = -this.y, this.z = -this.z, this;
    }
    dot(t) {
      return this.x * t.x + this.y * t.y + this.z * t.z;
    }
    lengthSq() {
      return this.x * this.x + this.y * this.y + this.z * this.z;
    }
    length() {
      return Math.sqrt(this.x * this.x + this.y * this.y + this.z * this.z);
    }
    manhattanLength() {
      return Math.abs(this.x) + Math.abs(this.y) + Math.abs(this.z);
    }
    normalize() {
      return this.divideScalar(this.length() || 1);
    }
    setLength(t) {
      return this.normalize().multiplyScalar(t);
    }
    lerp(t, e) {
      return this.x += (t.x - this.x) * e, this.y += (t.y - this.y) * e, this.z += (t.z - this.z) * e, this;
    }
    lerpVectors(t, e, n) {
      return this.x = t.x + (e.x - t.x) * n, this.y = t.y + (e.y - t.y) * n, this.z = t.z + (e.z - t.z) * n, this;
    }
    cross(t) {
      return this.crossVectors(this, t);
    }
    crossVectors(t, e) {
      let { x: n, y: i, z: r } = t, a = e.x, o = e.y, l = e.z;
      return this.x = i * l - r * o, this.y = r * a - n * l, this.z = n * o - i * a, this;
    }
    projectOnVector(t) {
      let e = t.lengthSq();
      if (e === 0)
        return this.set(0, 0, 0);
      let n = t.dot(this) / e;
      return this.copy(t).multiplyScalar(n);
    }
    projectOnPlane(t) {
      return jl.copy(this).projectOnVector(t), this.sub(jl);
    }
    reflect(t) {
      return this.sub(jl.copy(t).multiplyScalar(2 * this.dot(t)));
    }
    angleTo(t) {
      let e = Math.sqrt(this.lengthSq() * t.lengthSq());
      if (e === 0)
        return Math.PI / 2;
      let n = this.dot(t) / e;
      return Math.acos(kt(n, -1, 1));
    }
    distanceTo(t) {
      return Math.sqrt(this.distanceToSquared(t));
    }
    distanceToSquared(t) {
      let e = this.x - t.x, n = this.y - t.y, i = this.z - t.z;
      return e * e + n * n + i * i;
    }
    manhattanDistanceTo(t) {
      return Math.abs(this.x - t.x) + Math.abs(this.y - t.y) + Math.abs(this.z - t.z);
    }
    setFromSpherical(t) {
      return this.setFromSphericalCoords(t.radius, t.phi, t.theta);
    }
    setFromSphericalCoords(t, e, n) {
      let i = Math.sin(e) * t;
      return this.x = i * Math.sin(n), this.y = Math.cos(e) * t, this.z = i * Math.cos(n), this;
    }
    setFromCylindrical(t) {
      return this.setFromCylindricalCoords(t.radius, t.theta, t.y);
    }
    setFromCylindricalCoords(t, e, n) {
      return this.x = t * Math.sin(e), this.y = n, this.z = t * Math.cos(e), this;
    }
    setFromMatrixPosition(t) {
      let e = t.elements;
      return this.x = e[12], this.y = e[13], this.z = e[14], this;
    }
    setFromMatrixScale(t) {
      let e = this.setFromMatrixColumn(t, 0).length(), n = this.setFromMatrixColumn(t, 1).length(), i = this.setFromMatrixColumn(t, 2).length();
      return this.x = e, this.y = n, this.z = i, this;
    }
    setFromMatrixColumn(t, e) {
      return this.fromArray(t.elements, e * 4);
    }
    setFromMatrix3Column(t, e) {
      return this.fromArray(t.elements, e * 3);
    }
    setFromEuler(t) {
      return this.x = t._x, this.y = t._y, this.z = t._z, this;
    }
    setFromColor(t) {
      return this.x = t.r, this.y = t.g, this.z = t.b, this;
    }
    equals(t) {
      return t.x === this.x && t.y === this.y && t.z === this.z;
    }
    fromArray(t, e = 0) {
      return this.x = t[e], this.y = t[e + 1], this.z = t[e + 2], this;
    }
    toArray(t = [], e = 0) {
      return t[e] = this.x, t[e + 1] = this.y, t[e + 2] = this.z, t;
    }
    fromBufferAttribute(t, e) {
      return this.x = t.getX(e), this.y = t.getY(e), this.z = t.getZ(e), this;
    }
    random() {
      return this.x = Math.random(), this.y = Math.random(), this.z = Math.random(), this;
    }
    randomDirection() {
      let t = Math.random() * Math.PI * 2, e = Math.random() * 2 - 1, n = Math.sqrt(1 - e * e);
      return this.x = n * Math.cos(t), this.y = e, this.z = n * Math.sin(t), this;
    }
    *[Symbol.iterator]() {
      yield this.x, yield this.y, yield this.z;
    }
  };
  var jl = new w;
  var Wu = new Ue;
  var Gt = class s3 {
    constructor(t, e, n, i, r, a, o, l, c) {
      s3.prototype.isMatrix3 = true, this.elements = [1, 0, 0, 0, 1, 0, 0, 0, 1], t !== undefined && this.set(t, e, n, i, r, a, o, l, c);
    }
    set(t, e, n, i, r, a, o, l, c) {
      let h = this.elements;
      return h[0] = t, h[1] = i, h[2] = o, h[3] = e, h[4] = r, h[5] = l, h[6] = n, h[7] = a, h[8] = c, this;
    }
    identity() {
      return this.set(1, 0, 0, 0, 1, 0, 0, 0, 1), this;
    }
    copy(t) {
      let e = this.elements, n = t.elements;
      return e[0] = n[0], e[1] = n[1], e[2] = n[2], e[3] = n[3], e[4] = n[4], e[5] = n[5], e[6] = n[6], e[7] = n[7], e[8] = n[8], this;
    }
    extractBasis(t, e, n) {
      return t.setFromMatrix3Column(this, 0), e.setFromMatrix3Column(this, 1), n.setFromMatrix3Column(this, 2), this;
    }
    setFromMatrix4(t) {
      let e = t.elements;
      return this.set(e[0], e[4], e[8], e[1], e[5], e[9], e[2], e[6], e[10]), this;
    }
    multiply(t) {
      return this.multiplyMatrices(this, t);
    }
    premultiply(t) {
      return this.multiplyMatrices(t, this);
    }
    multiplyMatrices(t, e) {
      let n = t.elements, i = e.elements, r = this.elements, a = n[0], o = n[3], l = n[6], c = n[1], h = n[4], u = n[7], d = n[2], f = n[5], m = n[8], _ = i[0], g = i[3], p = i[6], y = i[1], v = i[4], x = i[7], R = i[2], T = i[5], I = i[8];
      return r[0] = a * _ + o * y + l * R, r[3] = a * g + o * v + l * T, r[6] = a * p + o * x + l * I, r[1] = c * _ + h * y + u * R, r[4] = c * g + h * v + u * T, r[7] = c * p + h * x + u * I, r[2] = d * _ + f * y + m * R, r[5] = d * g + f * v + m * T, r[8] = d * p + f * x + m * I, this;
    }
    multiplyScalar(t) {
      let e = this.elements;
      return e[0] *= t, e[3] *= t, e[6] *= t, e[1] *= t, e[4] *= t, e[7] *= t, e[2] *= t, e[5] *= t, e[8] *= t, this;
    }
    determinant() {
      let t = this.elements, e = t[0], n = t[1], i = t[2], r = t[3], a = t[4], o = t[5], l = t[6], c = t[7], h = t[8];
      return e * a * h - e * o * c - n * r * h + n * o * l + i * r * c - i * a * l;
    }
    invert() {
      let t = this.elements, e = t[0], n = t[1], i = t[2], r = t[3], a = t[4], o = t[5], l = t[6], c = t[7], h = t[8], u = h * a - o * c, d = o * l - h * r, f = c * r - a * l, m = e * u + n * d + i * f;
      if (m === 0)
        return this.set(0, 0, 0, 0, 0, 0, 0, 0, 0);
      let _ = 1 / m;
      return t[0] = u * _, t[1] = (i * c - h * n) * _, t[2] = (o * n - i * a) * _, t[3] = d * _, t[4] = (h * e - i * l) * _, t[5] = (i * r - o * e) * _, t[6] = f * _, t[7] = (n * l - c * e) * _, t[8] = (a * e - n * r) * _, this;
    }
    transpose() {
      let t, e = this.elements;
      return t = e[1], e[1] = e[3], e[3] = t, t = e[2], e[2] = e[6], e[6] = t, t = e[5], e[5] = e[7], e[7] = t, this;
    }
    getNormalMatrix(t) {
      return this.setFromMatrix4(t).invert().transpose();
    }
    transposeIntoArray(t) {
      let e = this.elements;
      return t[0] = e[0], t[1] = e[3], t[2] = e[6], t[3] = e[1], t[4] = e[4], t[5] = e[7], t[6] = e[2], t[7] = e[5], t[8] = e[8], this;
    }
    setUvTransform(t, e, n, i, r, a, o) {
      let l = Math.cos(r), c = Math.sin(r);
      return this.set(n * l, n * c, -n * (l * a + c * o) + a + t, -i * c, i * l, -i * (-c * a + l * o) + o + e, 0, 0, 1), this;
    }
    scale(t, e) {
      return this.premultiply(tc.makeScale(t, e)), this;
    }
    rotate(t) {
      return this.premultiply(tc.makeRotation(-t)), this;
    }
    translate(t, e) {
      return this.premultiply(tc.makeTranslation(t, e)), this;
    }
    makeTranslation(t, e) {
      return t.isVector2 ? this.set(1, 0, t.x, 0, 1, t.y, 0, 0, 1) : this.set(1, 0, t, 0, 1, e, 0, 0, 1), this;
    }
    makeRotation(t) {
      let e = Math.cos(t), n = Math.sin(t);
      return this.set(e, -n, 0, n, e, 0, 0, 0, 1), this;
    }
    makeScale(t, e) {
      return this.set(t, 0, 0, 0, e, 0, 0, 0, 1), this;
    }
    equals(t) {
      let e = this.elements, n = t.elements;
      for (let i = 0;i < 9; i++)
        if (e[i] !== n[i])
          return false;
      return true;
    }
    fromArray(t, e = 0) {
      for (let n = 0;n < 9; n++)
        this.elements[n] = t[n + e];
      return this;
    }
    toArray(t = [], e = 0) {
      let n = this.elements;
      return t[e] = n[0], t[e + 1] = n[1], t[e + 2] = n[2], t[e + 3] = n[3], t[e + 4] = n[4], t[e + 5] = n[5], t[e + 6] = n[6], t[e + 7] = n[7], t[e + 8] = n[8], t;
    }
    clone() {
      return new this.constructor().fromArray(this.elements);
    }
  };
  var tc = new Gt;
  function mu(s4) {
    for (let t = s4.length - 1;t >= 0; --t)
      if (s4[t] >= 65535)
        return true;
    return false;
  }
  function xs(s4) {
    return document.createElementNS("http://www.w3.org/1999/xhtml", s4);
  }
  function Hf() {
    let s4 = xs("canvas");
    return s4.style.display = "block", s4;
  }
  var Xu = {};
  function Ui(s4) {
    s4 in Xu || (Xu[s4] = true, console.warn(s4));
  }
  function Gf(s4, t, e) {
    return new Promise(function(n, i) {
      function r() {
        switch (s4.clientWaitSync(t, s4.SYNC_FLUSH_COMMANDS_BIT, 0)) {
          case s4.WAIT_FAILED:
            i();
            break;
          case s4.TIMEOUT_EXPIRED:
            setTimeout(r, e);
            break;
          default:
            n();
        }
      }
      setTimeout(r, e);
    });
  }
  function Wf(s4) {
    let t = s4.elements;
    t[2] = 0.5 * t[2] + 0.5 * t[3], t[6] = 0.5 * t[6] + 0.5 * t[7], t[10] = 0.5 * t[10] + 0.5 * t[11], t[14] = 0.5 * t[14] + 0.5 * t[15];
  }
  function Xf(s4) {
    let t = s4.elements;
    t[11] === -1 ? (t[10] = -t[10] - 1, t[14] = -t[14]) : (t[10] = -t[10], t[14] = -t[14] + 1);
  }
  var qu = new Gt().set(0.4123908, 0.3575843, 0.1804808, 0.212639, 0.7151687, 0.0721923, 0.0193308, 0.1191948, 0.9505322);
  var Yu = new Gt().set(3.2409699, -1.5373832, -0.4986108, -0.9692436, 1.8759675, 0.0415551, 0.0556301, -0.203977, 1.0569715);
  function Hm() {
    let s4 = { enabled: true, workingColorSpace: Li, spaces: {}, convert: function(i, r, a) {
      return this.enabled === false || r === a || !r || !a || (this.spaces[r].transfer === ae && (i.r = kn(i.r), i.g = kn(i.g), i.b = kn(i.b)), this.spaces[r].primaries !== this.spaces[a].primaries && (i.applyMatrix3(this.spaces[r].toXYZ), i.applyMatrix3(this.spaces[a].fromXYZ)), this.spaces[a].transfer === ae && (i.r = gs(i.r), i.g = gs(i.g), i.b = gs(i.b))), i;
    }, workingToColorSpace: function(i, r) {
      return this.convert(i, this.workingColorSpace, r);
    }, colorSpaceToWorking: function(i, r) {
      return this.convert(i, r, this.workingColorSpace);
    }, getPrimaries: function(i) {
      return this.spaces[i].primaries;
    }, getTransfer: function(i) {
      return i === Jn ? cr : this.spaces[i].transfer;
    }, getLuminanceCoefficients: function(i, r = this.workingColorSpace) {
      return i.fromArray(this.spaces[r].luminanceCoefficients);
    }, define: function(i) {
      Object.assign(this.spaces, i);
    }, _getMatrix: function(i, r, a) {
      return i.copy(this.spaces[r].toXYZ).multiply(this.spaces[a].fromXYZ);
    }, _getDrawingBufferColorSpace: function(i) {
      return this.spaces[i].outputColorSpaceConfig.drawingBufferColorSpace;
    }, _getUnpackColorSpace: function(i = this.workingColorSpace) {
      return this.spaces[i].workingColorSpaceConfig.unpackColorSpace;
    }, fromWorkingColorSpace: function(i, r) {
      return Ui("THREE.ColorManagement: .fromWorkingColorSpace() has been renamed to .workingToColorSpace()."), s4.workingToColorSpace(i, r);
    }, toWorkingColorSpace: function(i, r) {
      return Ui("THREE.ColorManagement: .toWorkingColorSpace() has been renamed to .colorSpaceToWorking()."), s4.colorSpaceToWorking(i, r);
    } }, t = [0.64, 0.33, 0.3, 0.6, 0.15, 0.06], e = [0.2126, 0.7152, 0.0722], n = [0.3127, 0.329];
    return s4.define({ [Li]: { primaries: t, whitePoint: n, transfer: cr, toXYZ: qu, fromXYZ: Yu, luminanceCoefficients: e, workingColorSpaceConfig: { unpackColorSpace: Xe }, outputColorSpaceConfig: { drawingBufferColorSpace: Xe } }, [Xe]: { primaries: t, whitePoint: n, transfer: ae, toXYZ: qu, fromXYZ: Yu, luminanceCoefficients: e, outputColorSpaceConfig: { drawingBufferColorSpace: Xe } } }), s4;
  }
  var Qt = Hm();
  function kn(s4) {
    return s4 < 0.04045 ? s4 * 0.0773993808 : Math.pow(s4 * 0.9478672986 + 0.0521327014, 2.4);
  }
  function gs(s4) {
    return s4 < 0.0031308 ? s4 * 12.92 : 1.055 * Math.pow(s4, 0.41666) - 0.055;
  }
  var Ki;
  var Xa = class {
    static getDataURL(t, e = "image/png") {
      if (/^data:/i.test(t.src) || typeof HTMLCanvasElement > "u")
        return t.src;
      let n;
      if (t instanceof HTMLCanvasElement)
        n = t;
      else {
        Ki === undefined && (Ki = xs("canvas")), Ki.width = t.width, Ki.height = t.height;
        let i = Ki.getContext("2d");
        t instanceof ImageData ? i.putImageData(t, 0, 0) : i.drawImage(t, 0, 0, t.width, t.height), n = Ki;
      }
      return n.toDataURL(e);
    }
    static sRGBToLinear(t) {
      if (typeof HTMLImageElement < "u" && t instanceof HTMLImageElement || typeof HTMLCanvasElement < "u" && t instanceof HTMLCanvasElement || typeof ImageBitmap < "u" && t instanceof ImageBitmap) {
        let e = xs("canvas");
        e.width = t.width, e.height = t.height;
        let n = e.getContext("2d");
        n.drawImage(t, 0, 0, t.width, t.height);
        let i = n.getImageData(0, 0, t.width, t.height), r = i.data;
        for (let a = 0;a < r.length; a++)
          r[a] = kn(r[a] / 255) * 255;
        return n.putImageData(i, 0, 0), e;
      } else if (t.data) {
        let e = t.data.slice(0);
        for (let n = 0;n < e.length; n++)
          e instanceof Uint8Array || e instanceof Uint8ClampedArray ? e[n] = Math.floor(kn(e[n] / 255) * 255) : e[n] = kn(e[n]);
        return { data: e, width: t.width, height: t.height };
      } else
        return console.warn("THREE.ImageUtils.sRGBToLinear(): Unsupported image type. No color space conversion applied."), t;
    }
  };
  var Gm = 0;
  var bn = class {
    constructor(t = null) {
      this.isSource = true, Object.defineProperty(this, "id", { value: Gm++ }), this.uuid = Qe(), this.data = t, this.dataReady = true, this.version = 0;
    }
    getSize(t) {
      let e = this.data;
      return e instanceof HTMLVideoElement ? t.set(e.videoWidth, e.videoHeight) : e !== null ? t.set(e.width, e.height, e.depth || 0) : t.set(0, 0, 0), t;
    }
    set needsUpdate(t) {
      t === true && this.version++;
    }
    toJSON(t) {
      let e = t === undefined || typeof t == "string";
      if (!e && t.images[this.uuid] !== undefined)
        return t.images[this.uuid];
      let n = { uuid: this.uuid, url: "" }, i = this.data;
      if (i !== null) {
        let r;
        if (Array.isArray(i)) {
          r = [];
          for (let a = 0, o = i.length;a < o; a++)
            i[a].isDataTexture ? r.push(ec(i[a].image)) : r.push(ec(i[a]));
        } else
          r = ec(i);
        n.url = r;
      }
      return e || (t.images[this.uuid] = n), n;
    }
  };
  function ec(s4) {
    return typeof HTMLImageElement < "u" && s4 instanceof HTMLImageElement || typeof HTMLCanvasElement < "u" && s4 instanceof HTMLCanvasElement || typeof ImageBitmap < "u" && s4 instanceof ImageBitmap ? Xa.getDataURL(s4) : s4.data ? { data: Array.from(s4.data), width: s4.width, height: s4.height, type: s4.data.constructor.name } : (console.warn("THREE.Texture: Unable to serialize Texture."), {});
  }
  var Wm = 0;
  var nc = new w;
  var ye = class s4 extends cn {
    constructor(t = s4.DEFAULT_IMAGE, e = s4.DEFAULT_MAPPING, n = an, i = an, r = Se, a = In, o = ke, l = xn, c = s4.DEFAULT_ANISOTROPY, h = Jn) {
      super(), this.isTexture = true, Object.defineProperty(this, "id", { value: Wm++ }), this.uuid = Qe(), this.name = "", this.source = new bn(t), this.mipmaps = [], this.mapping = e, this.channel = 0, this.wrapS = n, this.wrapT = i, this.magFilter = r, this.minFilter = a, this.anisotropy = c, this.format = o, this.internalFormat = null, this.type = l, this.offset = new $(0, 0), this.repeat = new $(1, 1), this.center = new $(0, 0), this.rotation = 0, this.matrixAutoUpdate = true, this.matrix = new Gt, this.generateMipmaps = true, this.premultiplyAlpha = false, this.flipY = true, this.unpackAlignment = 4, this.colorSpace = h, this.userData = {}, this.updateRanges = [], this.version = 0, this.onUpdate = null, this.renderTarget = null, this.isRenderTargetTexture = false, this.isArrayTexture = !!(t && t.depth && t.depth > 1), this.pmremVersion = 0;
    }
    get width() {
      return this.source.getSize(nc).x;
    }
    get height() {
      return this.source.getSize(nc).y;
    }
    get depth() {
      return this.source.getSize(nc).z;
    }
    get image() {
      return this.source.data;
    }
    set image(t = null) {
      this.source.data = t;
    }
    updateMatrix() {
      this.matrix.setUvTransform(this.offset.x, this.offset.y, this.repeat.x, this.repeat.y, this.rotation, this.center.x, this.center.y);
    }
    addUpdateRange(t, e) {
      this.updateRanges.push({ start: t, count: e });
    }
    clearUpdateRanges() {
      this.updateRanges.length = 0;
    }
    clone() {
      return new this.constructor().copy(this);
    }
    copy(t) {
      return this.name = t.name, this.source = t.source, this.mipmaps = t.mipmaps.slice(0), this.mapping = t.mapping, this.channel = t.channel, this.wrapS = t.wrapS, this.wrapT = t.wrapT, this.magFilter = t.magFilter, this.minFilter = t.minFilter, this.anisotropy = t.anisotropy, this.format = t.format, this.internalFormat = t.internalFormat, this.type = t.type, this.offset.copy(t.offset), this.repeat.copy(t.repeat), this.center.copy(t.center), this.rotation = t.rotation, this.matrixAutoUpdate = t.matrixAutoUpdate, this.matrix.copy(t.matrix), this.generateMipmaps = t.generateMipmaps, this.premultiplyAlpha = t.premultiplyAlpha, this.flipY = t.flipY, this.unpackAlignment = t.unpackAlignment, this.colorSpace = t.colorSpace, this.renderTarget = t.renderTarget, this.isRenderTargetTexture = t.isRenderTargetTexture, this.isArrayTexture = t.isArrayTexture, this.userData = JSON.parse(JSON.stringify(t.userData)), this.needsUpdate = true, this;
    }
    setValues(t) {
      for (let e in t) {
        let n = t[e];
        if (n === undefined) {
          console.warn(`THREE.Texture.setValues(): parameter '${e}' has value of undefined.`);
          continue;
        }
        let i = this[e];
        if (i === undefined) {
          console.warn(`THREE.Texture.setValues(): property '${e}' does not exist.`);
          continue;
        }
        i && n && i.isVector2 && n.isVector2 || i && n && i.isVector3 && n.isVector3 || i && n && i.isMatrix3 && n.isMatrix3 ? i.copy(n) : this[e] = n;
      }
    }
    toJSON(t) {
      let e = t === undefined || typeof t == "string";
      if (!e && t.textures[this.uuid] !== undefined)
        return t.textures[this.uuid];
      let n = { metadata: { version: 4.7, type: "Texture", generator: "Texture.toJSON" }, uuid: this.uuid, name: this.name, image: this.source.toJSON(t).uuid, mapping: this.mapping, channel: this.channel, repeat: [this.repeat.x, this.repeat.y], offset: [this.offset.x, this.offset.y], center: [this.center.x, this.center.y], rotation: this.rotation, wrap: [this.wrapS, this.wrapT], format: this.format, internalFormat: this.internalFormat, type: this.type, colorSpace: this.colorSpace, minFilter: this.minFilter, magFilter: this.magFilter, anisotropy: this.anisotropy, flipY: this.flipY, generateMipmaps: this.generateMipmaps, premultiplyAlpha: this.premultiplyAlpha, unpackAlignment: this.unpackAlignment };
      return Object.keys(this.userData).length > 0 && (n.userData = this.userData), e || (t.textures[this.uuid] = n), n;
    }
    dispose() {
      this.dispatchEvent({ type: "dispose" });
    }
    transformUv(t) {
      if (this.mapping !== ul)
        return t;
      if (t.applyMatrix3(this.matrix), t.x < 0 || t.x > 1)
        switch (this.wrapS) {
          case rr:
            t.x = t.x - Math.floor(t.x);
            break;
          case an:
            t.x = t.x < 0 ? 0 : 1;
            break;
          case ar:
            Math.abs(Math.floor(t.x) % 2) === 1 ? t.x = Math.ceil(t.x) - t.x : t.x = t.x - Math.floor(t.x);
            break;
        }
      if (t.y < 0 || t.y > 1)
        switch (this.wrapT) {
          case rr:
            t.y = t.y - Math.floor(t.y);
            break;
          case an:
            t.y = t.y < 0 ? 0 : 1;
            break;
          case ar:
            Math.abs(Math.floor(t.y) % 2) === 1 ? t.y = Math.ceil(t.y) - t.y : t.y = t.y - Math.floor(t.y);
            break;
        }
      return this.flipY && (t.y = 1 - t.y), t;
    }
    set needsUpdate(t) {
      t === true && (this.version++, this.source.needsUpdate = true);
    }
    set needsPMREMUpdate(t) {
      t === true && this.pmremVersion++;
    }
  };
  ye.DEFAULT_IMAGE = null;
  ye.DEFAULT_MAPPING = ul;
  ye.DEFAULT_ANISOTROPY = 1;
  var te = class s5 {
    constructor(t = 0, e = 0, n = 0, i = 1) {
      s5.prototype.isVector4 = true, this.x = t, this.y = e, this.z = n, this.w = i;
    }
    get width() {
      return this.z;
    }
    set width(t) {
      this.z = t;
    }
    get height() {
      return this.w;
    }
    set height(t) {
      this.w = t;
    }
    set(t, e, n, i) {
      return this.x = t, this.y = e, this.z = n, this.w = i, this;
    }
    setScalar(t) {
      return this.x = t, this.y = t, this.z = t, this.w = t, this;
    }
    setX(t) {
      return this.x = t, this;
    }
    setY(t) {
      return this.y = t, this;
    }
    setZ(t) {
      return this.z = t, this;
    }
    setW(t) {
      return this.w = t, this;
    }
    setComponent(t, e) {
      switch (t) {
        case 0:
          this.x = e;
          break;
        case 1:
          this.y = e;
          break;
        case 2:
          this.z = e;
          break;
        case 3:
          this.w = e;
          break;
        default:
          throw new Error("index is out of range: " + t);
      }
      return this;
    }
    getComponent(t) {
      switch (t) {
        case 0:
          return this.x;
        case 1:
          return this.y;
        case 2:
          return this.z;
        case 3:
          return this.w;
        default:
          throw new Error("index is out of range: " + t);
      }
    }
    clone() {
      return new this.constructor(this.x, this.y, this.z, this.w);
    }
    copy(t) {
      return this.x = t.x, this.y = t.y, this.z = t.z, this.w = t.w !== undefined ? t.w : 1, this;
    }
    add(t) {
      return this.x += t.x, this.y += t.y, this.z += t.z, this.w += t.w, this;
    }
    addScalar(t) {
      return this.x += t, this.y += t, this.z += t, this.w += t, this;
    }
    addVectors(t, e) {
      return this.x = t.x + e.x, this.y = t.y + e.y, this.z = t.z + e.z, this.w = t.w + e.w, this;
    }
    addScaledVector(t, e) {
      return this.x += t.x * e, this.y += t.y * e, this.z += t.z * e, this.w += t.w * e, this;
    }
    sub(t) {
      return this.x -= t.x, this.y -= t.y, this.z -= t.z, this.w -= t.w, this;
    }
    subScalar(t) {
      return this.x -= t, this.y -= t, this.z -= t, this.w -= t, this;
    }
    subVectors(t, e) {
      return this.x = t.x - e.x, this.y = t.y - e.y, this.z = t.z - e.z, this.w = t.w - e.w, this;
    }
    multiply(t) {
      return this.x *= t.x, this.y *= t.y, this.z *= t.z, this.w *= t.w, this;
    }
    multiplyScalar(t) {
      return this.x *= t, this.y *= t, this.z *= t, this.w *= t, this;
    }
    applyMatrix4(t) {
      let e = this.x, n = this.y, i = this.z, r = this.w, a = t.elements;
      return this.x = a[0] * e + a[4] * n + a[8] * i + a[12] * r, this.y = a[1] * e + a[5] * n + a[9] * i + a[13] * r, this.z = a[2] * e + a[6] * n + a[10] * i + a[14] * r, this.w = a[3] * e + a[7] * n + a[11] * i + a[15] * r, this;
    }
    divide(t) {
      return this.x /= t.x, this.y /= t.y, this.z /= t.z, this.w /= t.w, this;
    }
    divideScalar(t) {
      return this.multiplyScalar(1 / t);
    }
    setAxisAngleFromQuaternion(t) {
      this.w = 2 * Math.acos(t.w);
      let e = Math.sqrt(1 - t.w * t.w);
      return e < 0.0001 ? (this.x = 1, this.y = 0, this.z = 0) : (this.x = t.x / e, this.y = t.y / e, this.z = t.z / e), this;
    }
    setAxisAngleFromRotationMatrix(t) {
      let e, n, i, r, l = t.elements, c = l[0], h = l[4], u = l[8], d = l[1], f = l[5], m = l[9], _ = l[2], g = l[6], p = l[10];
      if (Math.abs(h - d) < 0.01 && Math.abs(u - _) < 0.01 && Math.abs(m - g) < 0.01) {
        if (Math.abs(h + d) < 0.1 && Math.abs(u + _) < 0.1 && Math.abs(m + g) < 0.1 && Math.abs(c + f + p - 3) < 0.1)
          return this.set(1, 0, 0, 0), this;
        e = Math.PI;
        let v = (c + 1) / 2, x = (f + 1) / 2, R = (p + 1) / 2, T = (h + d) / 4, I = (u + _) / 4, P = (m + g) / 4;
        return v > x && v > R ? v < 0.01 ? (n = 0, i = 0.707106781, r = 0.707106781) : (n = Math.sqrt(v), i = T / n, r = I / n) : x > R ? x < 0.01 ? (n = 0.707106781, i = 0, r = 0.707106781) : (i = Math.sqrt(x), n = T / i, r = P / i) : R < 0.01 ? (n = 0.707106781, i = 0.707106781, r = 0) : (r = Math.sqrt(R), n = I / r, i = P / r), this.set(n, i, r, e), this;
      }
      let y = Math.sqrt((g - m) * (g - m) + (u - _) * (u - _) + (d - h) * (d - h));
      return Math.abs(y) < 0.001 && (y = 1), this.x = (g - m) / y, this.y = (u - _) / y, this.z = (d - h) / y, this.w = Math.acos((c + f + p - 1) / 2), this;
    }
    setFromMatrixPosition(t) {
      let e = t.elements;
      return this.x = e[12], this.y = e[13], this.z = e[14], this.w = e[15], this;
    }
    min(t) {
      return this.x = Math.min(this.x, t.x), this.y = Math.min(this.y, t.y), this.z = Math.min(this.z, t.z), this.w = Math.min(this.w, t.w), this;
    }
    max(t) {
      return this.x = Math.max(this.x, t.x), this.y = Math.max(this.y, t.y), this.z = Math.max(this.z, t.z), this.w = Math.max(this.w, t.w), this;
    }
    clamp(t, e) {
      return this.x = kt(this.x, t.x, e.x), this.y = kt(this.y, t.y, e.y), this.z = kt(this.z, t.z, e.z), this.w = kt(this.w, t.w, e.w), this;
    }
    clampScalar(t, e) {
      return this.x = kt(this.x, t, e), this.y = kt(this.y, t, e), this.z = kt(this.z, t, e), this.w = kt(this.w, t, e), this;
    }
    clampLength(t, e) {
      let n = this.length();
      return this.divideScalar(n || 1).multiplyScalar(kt(n, t, e));
    }
    floor() {
      return this.x = Math.floor(this.x), this.y = Math.floor(this.y), this.z = Math.floor(this.z), this.w = Math.floor(this.w), this;
    }
    ceil() {
      return this.x = Math.ceil(this.x), this.y = Math.ceil(this.y), this.z = Math.ceil(this.z), this.w = Math.ceil(this.w), this;
    }
    round() {
      return this.x = Math.round(this.x), this.y = Math.round(this.y), this.z = Math.round(this.z), this.w = Math.round(this.w), this;
    }
    roundToZero() {
      return this.x = Math.trunc(this.x), this.y = Math.trunc(this.y), this.z = Math.trunc(this.z), this.w = Math.trunc(this.w), this;
    }
    negate() {
      return this.x = -this.x, this.y = -this.y, this.z = -this.z, this.w = -this.w, this;
    }
    dot(t) {
      return this.x * t.x + this.y * t.y + this.z * t.z + this.w * t.w;
    }
    lengthSq() {
      return this.x * this.x + this.y * this.y + this.z * this.z + this.w * this.w;
    }
    length() {
      return Math.sqrt(this.x * this.x + this.y * this.y + this.z * this.z + this.w * this.w);
    }
    manhattanLength() {
      return Math.abs(this.x) + Math.abs(this.y) + Math.abs(this.z) + Math.abs(this.w);
    }
    normalize() {
      return this.divideScalar(this.length() || 1);
    }
    setLength(t) {
      return this.normalize().multiplyScalar(t);
    }
    lerp(t, e) {
      return this.x += (t.x - this.x) * e, this.y += (t.y - this.y) * e, this.z += (t.z - this.z) * e, this.w += (t.w - this.w) * e, this;
    }
    lerpVectors(t, e, n) {
      return this.x = t.x + (e.x - t.x) * n, this.y = t.y + (e.y - t.y) * n, this.z = t.z + (e.z - t.z) * n, this.w = t.w + (e.w - t.w) * n, this;
    }
    equals(t) {
      return t.x === this.x && t.y === this.y && t.z === this.z && t.w === this.w;
    }
    fromArray(t, e = 0) {
      return this.x = t[e], this.y = t[e + 1], this.z = t[e + 2], this.w = t[e + 3], this;
    }
    toArray(t = [], e = 0) {
      return t[e] = this.x, t[e + 1] = this.y, t[e + 2] = this.z, t[e + 3] = this.w, t;
    }
    fromBufferAttribute(t, e) {
      return this.x = t.getX(e), this.y = t.getY(e), this.z = t.getZ(e), this.w = t.getW(e), this;
    }
    random() {
      return this.x = Math.random(), this.y = Math.random(), this.z = Math.random(), this.w = Math.random(), this;
    }
    *[Symbol.iterator]() {
      yield this.x, yield this.y, yield this.z, yield this.w;
    }
  };
  var dr = class extends cn {
    constructor(t = 1, e = 1, n = {}) {
      super(), n = Object.assign({ generateMipmaps: false, internalFormat: null, minFilter: Se, depthBuffer: true, stencilBuffer: false, resolveDepthBuffer: true, resolveStencilBuffer: true, depthTexture: null, samples: 0, count: 1, depth: 1, multiview: false }, n), this.isRenderTarget = true, this.width = t, this.height = e, this.depth = n.depth, this.scissor = new te(0, 0, t, e), this.scissorTest = false, this.viewport = new te(0, 0, t, e);
      let i = { width: t, height: e, depth: n.depth }, r = new ye(i);
      this.textures = [];
      let a = n.count;
      for (let o = 0;o < a; o++)
        this.textures[o] = r.clone(), this.textures[o].isRenderTargetTexture = true, this.textures[o].renderTarget = this;
      this._setTextureOptions(n), this.depthBuffer = n.depthBuffer, this.stencilBuffer = n.stencilBuffer, this.resolveDepthBuffer = n.resolveDepthBuffer, this.resolveStencilBuffer = n.resolveStencilBuffer, this._depthTexture = null, this.depthTexture = n.depthTexture, this.samples = n.samples, this.multiview = n.multiview;
    }
    _setTextureOptions(t = {}) {
      let e = { minFilter: Se, generateMipmaps: false, flipY: false, internalFormat: null };
      t.mapping !== undefined && (e.mapping = t.mapping), t.wrapS !== undefined && (e.wrapS = t.wrapS), t.wrapT !== undefined && (e.wrapT = t.wrapT), t.wrapR !== undefined && (e.wrapR = t.wrapR), t.magFilter !== undefined && (e.magFilter = t.magFilter), t.minFilter !== undefined && (e.minFilter = t.minFilter), t.format !== undefined && (e.format = t.format), t.type !== undefined && (e.type = t.type), t.anisotropy !== undefined && (e.anisotropy = t.anisotropy), t.colorSpace !== undefined && (e.colorSpace = t.colorSpace), t.flipY !== undefined && (e.flipY = t.flipY), t.generateMipmaps !== undefined && (e.generateMipmaps = t.generateMipmaps), t.internalFormat !== undefined && (e.internalFormat = t.internalFormat);
      for (let n = 0;n < this.textures.length; n++)
        this.textures[n].setValues(e);
    }
    get texture() {
      return this.textures[0];
    }
    set texture(t) {
      this.textures[0] = t;
    }
    set depthTexture(t) {
      this._depthTexture !== null && (this._depthTexture.renderTarget = null), t !== null && (t.renderTarget = this), this._depthTexture = t;
    }
    get depthTexture() {
      return this._depthTexture;
    }
    setSize(t, e, n = 1) {
      if (this.width !== t || this.height !== e || this.depth !== n) {
        this.width = t, this.height = e, this.depth = n;
        for (let i = 0, r = this.textures.length;i < r; i++)
          this.textures[i].image.width = t, this.textures[i].image.height = e, this.textures[i].image.depth = n, this.textures[i].isArrayTexture = this.textures[i].image.depth > 1;
        this.dispose();
      }
      this.viewport.set(0, 0, t, e), this.scissor.set(0, 0, t, e);
    }
    clone() {
      return new this.constructor().copy(this);
    }
    copy(t) {
      this.width = t.width, this.height = t.height, this.depth = t.depth, this.scissor.copy(t.scissor), this.scissorTest = t.scissorTest, this.viewport.copy(t.viewport), this.textures.length = 0;
      for (let e = 0, n = t.textures.length;e < n; e++) {
        this.textures[e] = t.textures[e].clone(), this.textures[e].isRenderTargetTexture = true, this.textures[e].renderTarget = this;
        let i = Object.assign({}, t.textures[e].image);
        this.textures[e].source = new bn(i);
      }
      return this.depthBuffer = t.depthBuffer, this.stencilBuffer = t.stencilBuffer, this.resolveDepthBuffer = t.resolveDepthBuffer, this.resolveStencilBuffer = t.resolveStencilBuffer, t.depthTexture !== null && (this.depthTexture = t.depthTexture.clone()), this.samples = t.samples, this;
    }
    dispose() {
      this.dispatchEvent({ type: "dispose" });
    }
  };
  var hn = class extends dr {
    constructor(t = 1, e = 1, n = {}) {
      super(t, e, n), this.isWebGLRenderTarget = true;
    }
  };
  var vs = class extends ye {
    constructor(t = null, e = 1, n = 1, i = 1) {
      super(null), this.isDataArrayTexture = true, this.image = { data: t, width: e, height: n, depth: i }, this.magFilter = Re, this.minFilter = Re, this.wrapR = an, this.generateMipmaps = false, this.flipY = false, this.unpackAlignment = 1, this.layerUpdates = new Set;
    }
    addLayerUpdate(t) {
      this.layerUpdates.add(t);
    }
    clearLayerUpdates() {
      this.layerUpdates.clear();
    }
  };
  var ys = class extends ye {
    constructor(t = null, e = 1, n = 1, i = 1) {
      super(null), this.isData3DTexture = true, this.image = { data: t, width: e, height: n, depth: i }, this.magFilter = Re, this.minFilter = Re, this.wrapR = an, this.generateMipmaps = false, this.flipY = false, this.unpackAlignment = 1;
    }
  };
  var we = class {
    constructor(t = new w(1 / 0, 1 / 0, 1 / 0), e = new w(-1 / 0, -1 / 0, -1 / 0)) {
      this.isBox3 = true, this.min = t, this.max = e;
    }
    set(t, e) {
      return this.min.copy(t), this.max.copy(e), this;
    }
    setFromArray(t) {
      this.makeEmpty();
      for (let e = 0, n = t.length;e < n; e += 3)
        this.expandByPoint(fn.fromArray(t, e));
      return this;
    }
    setFromBufferAttribute(t) {
      this.makeEmpty();
      for (let e = 0, n = t.count;e < n; e++)
        this.expandByPoint(fn.fromBufferAttribute(t, e));
      return this;
    }
    setFromPoints(t) {
      this.makeEmpty();
      for (let e = 0, n = t.length;e < n; e++)
        this.expandByPoint(t[e]);
      return this;
    }
    setFromCenterAndSize(t, e) {
      let n = fn.copy(e).multiplyScalar(0.5);
      return this.min.copy(t).sub(n), this.max.copy(t).add(n), this;
    }
    setFromObject(t, e = false) {
      return this.makeEmpty(), this.expandByObject(t, e);
    }
    clone() {
      return new this.constructor().copy(this);
    }
    copy(t) {
      return this.min.copy(t.min), this.max.copy(t.max), this;
    }
    makeEmpty() {
      return this.min.x = this.min.y = this.min.z = 1 / 0, this.max.x = this.max.y = this.max.z = -1 / 0, this;
    }
    isEmpty() {
      return this.max.x < this.min.x || this.max.y < this.min.y || this.max.z < this.min.z;
    }
    getCenter(t) {
      return this.isEmpty() ? t.set(0, 0, 0) : t.addVectors(this.min, this.max).multiplyScalar(0.5);
    }
    getSize(t) {
      return this.isEmpty() ? t.set(0, 0, 0) : t.subVectors(this.max, this.min);
    }
    expandByPoint(t) {
      return this.min.min(t), this.max.max(t), this;
    }
    expandByVector(t) {
      return this.min.sub(t), this.max.add(t), this;
    }
    expandByScalar(t) {
      return this.min.addScalar(-t), this.max.addScalar(t), this;
    }
    expandByObject(t, e = false) {
      t.updateWorldMatrix(false, false);
      let n = t.geometry;
      if (n !== undefined) {
        let r = n.getAttribute("position");
        if (e === true && r !== undefined && t.isInstancedMesh !== true)
          for (let a = 0, o = r.count;a < o; a++)
            t.isMesh === true ? t.getVertexPosition(a, fn) : fn.fromBufferAttribute(r, a), fn.applyMatrix4(t.matrixWorld), this.expandByPoint(fn);
        else
          t.boundingBox !== undefined ? (t.boundingBox === null && t.computeBoundingBox(), jr.copy(t.boundingBox)) : (n.boundingBox === null && n.computeBoundingBox(), jr.copy(n.boundingBox)), jr.applyMatrix4(t.matrixWorld), this.union(jr);
      }
      let i = t.children;
      for (let r = 0, a = i.length;r < a; r++)
        this.expandByObject(i[r], e);
      return this;
    }
    containsPoint(t) {
      return t.x >= this.min.x && t.x <= this.max.x && t.y >= this.min.y && t.y <= this.max.y && t.z >= this.min.z && t.z <= this.max.z;
    }
    containsBox(t) {
      return this.min.x <= t.min.x && t.max.x <= this.max.x && this.min.y <= t.min.y && t.max.y <= this.max.y && this.min.z <= t.min.z && t.max.z <= this.max.z;
    }
    getParameter(t, e) {
      return e.set((t.x - this.min.x) / (this.max.x - this.min.x), (t.y - this.min.y) / (this.max.y - this.min.y), (t.z - this.min.z) / (this.max.z - this.min.z));
    }
    intersectsBox(t) {
      return t.max.x >= this.min.x && t.min.x <= this.max.x && t.max.y >= this.min.y && t.min.y <= this.max.y && t.max.z >= this.min.z && t.min.z <= this.max.z;
    }
    intersectsSphere(t) {
      return this.clampPoint(t.center, fn), fn.distanceToSquared(t.center) <= t.radius * t.radius;
    }
    intersectsPlane(t) {
      let e, n;
      return t.normal.x > 0 ? (e = t.normal.x * this.min.x, n = t.normal.x * this.max.x) : (e = t.normal.x * this.max.x, n = t.normal.x * this.min.x), t.normal.y > 0 ? (e += t.normal.y * this.min.y, n += t.normal.y * this.max.y) : (e += t.normal.y * this.max.y, n += t.normal.y * this.min.y), t.normal.z > 0 ? (e += t.normal.z * this.min.z, n += t.normal.z * this.max.z) : (e += t.normal.z * this.max.z, n += t.normal.z * this.min.z), e <= -t.constant && n >= -t.constant;
    }
    intersectsTriangle(t) {
      if (this.isEmpty())
        return false;
      this.getCenter(Hs), ta.subVectors(this.max, Hs), Qi.subVectors(t.a, Hs), ji.subVectors(t.b, Hs), ts.subVectors(t.c, Hs), $n.subVectors(ji, Qi), Kn.subVectors(ts, ji), fi.subVectors(Qi, ts);
      let e = [0, -$n.z, $n.y, 0, -Kn.z, Kn.y, 0, -fi.z, fi.y, $n.z, 0, -$n.x, Kn.z, 0, -Kn.x, fi.z, 0, -fi.x, -$n.y, $n.x, 0, -Kn.y, Kn.x, 0, -fi.y, fi.x, 0];
      return !ic(e, Qi, ji, ts, ta) || (e = [1, 0, 0, 0, 1, 0, 0, 0, 1], !ic(e, Qi, ji, ts, ta)) ? false : (ea.crossVectors($n, Kn), e = [ea.x, ea.y, ea.z], ic(e, Qi, ji, ts, ta));
    }
    clampPoint(t, e) {
      return e.copy(t).clamp(this.min, this.max);
    }
    distanceToPoint(t) {
      return this.clampPoint(t, fn).distanceTo(t);
    }
    getBoundingSphere(t) {
      return this.isEmpty() ? t.makeEmpty() : (this.getCenter(t.center), t.radius = this.getSize(fn).length() * 0.5), t;
    }
    intersect(t) {
      return this.min.max(t.min), this.max.min(t.max), this.isEmpty() && this.makeEmpty(), this;
    }
    union(t) {
      return this.min.min(t.min), this.max.max(t.max), this;
    }
    applyMatrix4(t) {
      return this.isEmpty() ? this : (Dn[0].set(this.min.x, this.min.y, this.min.z).applyMatrix4(t), Dn[1].set(this.min.x, this.min.y, this.max.z).applyMatrix4(t), Dn[2].set(this.min.x, this.max.y, this.min.z).applyMatrix4(t), Dn[3].set(this.min.x, this.max.y, this.max.z).applyMatrix4(t), Dn[4].set(this.max.x, this.min.y, this.min.z).applyMatrix4(t), Dn[5].set(this.max.x, this.min.y, this.max.z).applyMatrix4(t), Dn[6].set(this.max.x, this.max.y, this.min.z).applyMatrix4(t), Dn[7].set(this.max.x, this.max.y, this.max.z).applyMatrix4(t), this.setFromPoints(Dn), this);
    }
    translate(t) {
      return this.min.add(t), this.max.add(t), this;
    }
    equals(t) {
      return t.min.equals(this.min) && t.max.equals(this.max);
    }
    toJSON() {
      return { min: this.min.toArray(), max: this.max.toArray() };
    }
    fromJSON(t) {
      return this.min.fromArray(t.min), this.max.fromArray(t.max), this;
    }
  };
  var Dn = [new w, new w, new w, new w, new w, new w, new w, new w];
  var fn = new w;
  var jr = new we;
  var Qi = new w;
  var ji = new w;
  var ts = new w;
  var $n = new w;
  var Kn = new w;
  var fi = new w;
  var Hs = new w;
  var ta = new w;
  var ea = new w;
  var pi = new w;
  function ic(s6, t, e, n, i) {
    for (let r = 0, a = s6.length - 3;r <= a; r += 3) {
      pi.fromArray(s6, r);
      let o = i.x * Math.abs(pi.x) + i.y * Math.abs(pi.y) + i.z * Math.abs(pi.z), l = t.dot(pi), c = e.dot(pi), h = n.dot(pi);
      if (Math.max(-Math.max(l, c, h), Math.min(l, c, h)) > o)
        return false;
    }
    return true;
  }
  var Xm = new we;
  var Gs = new w;
  var sc = new w;
  var be = class {
    constructor(t = new w, e = -1) {
      this.isSphere = true, this.center = t, this.radius = e;
    }
    set(t, e) {
      return this.center.copy(t), this.radius = e, this;
    }
    setFromPoints(t, e) {
      let n = this.center;
      e !== undefined ? n.copy(e) : Xm.setFromPoints(t).getCenter(n);
      let i = 0;
      for (let r = 0, a = t.length;r < a; r++)
        i = Math.max(i, n.distanceToSquared(t[r]));
      return this.radius = Math.sqrt(i), this;
    }
    copy(t) {
      return this.center.copy(t.center), this.radius = t.radius, this;
    }
    isEmpty() {
      return this.radius < 0;
    }
    makeEmpty() {
      return this.center.set(0, 0, 0), this.radius = -1, this;
    }
    containsPoint(t) {
      return t.distanceToSquared(this.center) <= this.radius * this.radius;
    }
    distanceToPoint(t) {
      return t.distanceTo(this.center) - this.radius;
    }
    intersectsSphere(t) {
      let e = this.radius + t.radius;
      return t.center.distanceToSquared(this.center) <= e * e;
    }
    intersectsBox(t) {
      return t.intersectsSphere(this);
    }
    intersectsPlane(t) {
      return Math.abs(t.distanceToPoint(this.center)) <= this.radius;
    }
    clampPoint(t, e) {
      let n = this.center.distanceToSquared(t);
      return e.copy(t), n > this.radius * this.radius && (e.sub(this.center).normalize(), e.multiplyScalar(this.radius).add(this.center)), e;
    }
    getBoundingBox(t) {
      return this.isEmpty() ? (t.makeEmpty(), t) : (t.set(this.center, this.center), t.expandByScalar(this.radius), t);
    }
    applyMatrix4(t) {
      return this.center.applyMatrix4(t), this.radius = this.radius * t.getMaxScaleOnAxis(), this;
    }
    translate(t) {
      return this.center.add(t), this;
    }
    expandByPoint(t) {
      if (this.isEmpty())
        return this.center.copy(t), this.radius = 0, this;
      Gs.subVectors(t, this.center);
      let e = Gs.lengthSq();
      if (e > this.radius * this.radius) {
        let n = Math.sqrt(e), i = (n - this.radius) * 0.5;
        this.center.addScaledVector(Gs, i / n), this.radius += i;
      }
      return this;
    }
    union(t) {
      return t.isEmpty() ? this : this.isEmpty() ? (this.copy(t), this) : (this.center.equals(t.center) === true ? this.radius = Math.max(this.radius, t.radius) : (sc.subVectors(t.center, this.center).setLength(t.radius), this.expandByPoint(Gs.copy(t.center).add(sc)), this.expandByPoint(Gs.copy(t.center).sub(sc))), this);
    }
    equals(t) {
      return t.center.equals(this.center) && t.radius === this.radius;
    }
    clone() {
      return new this.constructor().copy(this);
    }
    toJSON() {
      return { radius: this.radius, center: this.center.toArray() };
    }
    fromJSON(t) {
      return this.radius = t.radius, this.center.fromArray(t.center), this;
    }
  };
  var Un = new w;
  var rc = new w;
  var na = new w;
  var Qn = new w;
  var ac = new w;
  var ia = new w;
  var oc = new w;
  var ri = class {
    constructor(t = new w, e = new w(0, 0, -1)) {
      this.origin = t, this.direction = e;
    }
    set(t, e) {
      return this.origin.copy(t), this.direction.copy(e), this;
    }
    copy(t) {
      return this.origin.copy(t.origin), this.direction.copy(t.direction), this;
    }
    at(t, e) {
      return e.copy(this.origin).addScaledVector(this.direction, t);
    }
    lookAt(t) {
      return this.direction.copy(t).sub(this.origin).normalize(), this;
    }
    recast(t) {
      return this.origin.copy(this.at(t, Un)), this;
    }
    closestPointToPoint(t, e) {
      e.subVectors(t, this.origin);
      let n = e.dot(this.direction);
      return n < 0 ? e.copy(this.origin) : e.copy(this.origin).addScaledVector(this.direction, n);
    }
    distanceToPoint(t) {
      return Math.sqrt(this.distanceSqToPoint(t));
    }
    distanceSqToPoint(t) {
      let e = Un.subVectors(t, this.origin).dot(this.direction);
      return e < 0 ? this.origin.distanceToSquared(t) : (Un.copy(this.origin).addScaledVector(this.direction, e), Un.distanceToSquared(t));
    }
    distanceSqToSegment(t, e, n, i) {
      rc.copy(t).add(e).multiplyScalar(0.5), na.copy(e).sub(t).normalize(), Qn.copy(this.origin).sub(rc);
      let r = t.distanceTo(e) * 0.5, a = -this.direction.dot(na), o = Qn.dot(this.direction), l = -Qn.dot(na), c = Qn.lengthSq(), h = Math.abs(1 - a * a), u, d, f, m;
      if (h > 0)
        if (u = a * l - o, d = a * o - l, m = r * h, u >= 0)
          if (d >= -m)
            if (d <= m) {
              let _ = 1 / h;
              u *= _, d *= _, f = u * (u + a * d + 2 * o) + d * (a * u + d + 2 * l) + c;
            } else
              d = r, u = Math.max(0, -(a * d + o)), f = -u * u + d * (d + 2 * l) + c;
          else
            d = -r, u = Math.max(0, -(a * d + o)), f = -u * u + d * (d + 2 * l) + c;
        else
          d <= -m ? (u = Math.max(0, -(-a * r + o)), d = u > 0 ? -r : Math.min(Math.max(-r, -l), r), f = -u * u + d * (d + 2 * l) + c) : d <= m ? (u = 0, d = Math.min(Math.max(-r, -l), r), f = d * (d + 2 * l) + c) : (u = Math.max(0, -(a * r + o)), d = u > 0 ? r : Math.min(Math.max(-r, -l), r), f = -u * u + d * (d + 2 * l) + c);
      else
        d = a > 0 ? -r : r, u = Math.max(0, -(a * d + o)), f = -u * u + d * (d + 2 * l) + c;
      return n && n.copy(this.origin).addScaledVector(this.direction, u), i && i.copy(rc).addScaledVector(na, d), f;
    }
    intersectSphere(t, e) {
      Un.subVectors(t.center, this.origin);
      let n = Un.dot(this.direction), i = Un.dot(Un) - n * n, r = t.radius * t.radius;
      if (i > r)
        return null;
      let a = Math.sqrt(r - i), o = n - a, l = n + a;
      return l < 0 ? null : o < 0 ? this.at(l, e) : this.at(o, e);
    }
    intersectsSphere(t) {
      return t.radius < 0 ? false : this.distanceSqToPoint(t.center) <= t.radius * t.radius;
    }
    distanceToPlane(t) {
      let e = t.normal.dot(this.direction);
      if (e === 0)
        return t.distanceToPoint(this.origin) === 0 ? 0 : null;
      let n = -(this.origin.dot(t.normal) + t.constant) / e;
      return n >= 0 ? n : null;
    }
    intersectPlane(t, e) {
      let n = this.distanceToPlane(t);
      return n === null ? null : this.at(n, e);
    }
    intersectsPlane(t) {
      let e = t.distanceToPoint(this.origin);
      return e === 0 || t.normal.dot(this.direction) * e < 0;
    }
    intersectBox(t, e) {
      let n, i, r, a, o, l, c = 1 / this.direction.x, h = 1 / this.direction.y, u = 1 / this.direction.z, d = this.origin;
      return c >= 0 ? (n = (t.min.x - d.x) * c, i = (t.max.x - d.x) * c) : (n = (t.max.x - d.x) * c, i = (t.min.x - d.x) * c), h >= 0 ? (r = (t.min.y - d.y) * h, a = (t.max.y - d.y) * h) : (r = (t.max.y - d.y) * h, a = (t.min.y - d.y) * h), n > a || r > i || ((r > n || isNaN(n)) && (n = r), (a < i || isNaN(i)) && (i = a), u >= 0 ? (o = (t.min.z - d.z) * u, l = (t.max.z - d.z) * u) : (o = (t.max.z - d.z) * u, l = (t.min.z - d.z) * u), n > l || o > i) || ((o > n || n !== n) && (n = o), (l < i || i !== i) && (i = l), i < 0) ? null : this.at(n >= 0 ? n : i, e);
    }
    intersectsBox(t) {
      return this.intersectBox(t, Un) !== null;
    }
    intersectTriangle(t, e, n, i, r) {
      ac.subVectors(e, t), ia.subVectors(n, t), oc.crossVectors(ac, ia);
      let a = this.direction.dot(oc), o;
      if (a > 0) {
        if (i)
          return null;
        o = 1;
      } else if (a < 0)
        o = -1, a = -a;
      else
        return null;
      Qn.subVectors(this.origin, t);
      let l = o * this.direction.dot(ia.crossVectors(Qn, ia));
      if (l < 0)
        return null;
      let c = o * this.direction.dot(ac.cross(Qn));
      if (c < 0 || l + c > a)
        return null;
      let h = -o * Qn.dot(oc);
      return h < 0 ? null : this.at(h / a, r);
    }
    applyMatrix4(t) {
      return this.origin.applyMatrix4(t), this.direction.transformDirection(t), this;
    }
    equals(t) {
      return t.origin.equals(this.origin) && t.direction.equals(this.direction);
    }
    clone() {
      return new this.constructor().copy(this);
    }
  };
  var Ft = class s6 {
    constructor(t, e, n, i, r, a, o, l, c, h, u, d, f, m, _, g) {
      s6.prototype.isMatrix4 = true, this.elements = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1], t !== undefined && this.set(t, e, n, i, r, a, o, l, c, h, u, d, f, m, _, g);
    }
    set(t, e, n, i, r, a, o, l, c, h, u, d, f, m, _, g) {
      let p = this.elements;
      return p[0] = t, p[4] = e, p[8] = n, p[12] = i, p[1] = r, p[5] = a, p[9] = o, p[13] = l, p[2] = c, p[6] = h, p[10] = u, p[14] = d, p[3] = f, p[7] = m, p[11] = _, p[15] = g, this;
    }
    identity() {
      return this.set(1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1), this;
    }
    clone() {
      return new s6().fromArray(this.elements);
    }
    copy(t) {
      let e = this.elements, n = t.elements;
      return e[0] = n[0], e[1] = n[1], e[2] = n[2], e[3] = n[3], e[4] = n[4], e[5] = n[5], e[6] = n[6], e[7] = n[7], e[8] = n[8], e[9] = n[9], e[10] = n[10], e[11] = n[11], e[12] = n[12], e[13] = n[13], e[14] = n[14], e[15] = n[15], this;
    }
    copyPosition(t) {
      let e = this.elements, n = t.elements;
      return e[12] = n[12], e[13] = n[13], e[14] = n[14], this;
    }
    setFromMatrix3(t) {
      let e = t.elements;
      return this.set(e[0], e[3], e[6], 0, e[1], e[4], e[7], 0, e[2], e[5], e[8], 0, 0, 0, 0, 1), this;
    }
    extractBasis(t, e, n) {
      return t.setFromMatrixColumn(this, 0), e.setFromMatrixColumn(this, 1), n.setFromMatrixColumn(this, 2), this;
    }
    makeBasis(t, e, n) {
      return this.set(t.x, e.x, n.x, 0, t.y, e.y, n.y, 0, t.z, e.z, n.z, 0, 0, 0, 0, 1), this;
    }
    extractRotation(t) {
      let e = this.elements, n = t.elements, i = 1 / es.setFromMatrixColumn(t, 0).length(), r = 1 / es.setFromMatrixColumn(t, 1).length(), a = 1 / es.setFromMatrixColumn(t, 2).length();
      return e[0] = n[0] * i, e[1] = n[1] * i, e[2] = n[2] * i, e[3] = 0, e[4] = n[4] * r, e[5] = n[5] * r, e[6] = n[6] * r, e[7] = 0, e[8] = n[8] * a, e[9] = n[9] * a, e[10] = n[10] * a, e[11] = 0, e[12] = 0, e[13] = 0, e[14] = 0, e[15] = 1, this;
    }
    makeRotationFromEuler(t) {
      let e = this.elements, n = t.x, i = t.y, r = t.z, a = Math.cos(n), o = Math.sin(n), l = Math.cos(i), c = Math.sin(i), h = Math.cos(r), u = Math.sin(r);
      if (t.order === "XYZ") {
        let d = a * h, f = a * u, m = o * h, _ = o * u;
        e[0] = l * h, e[4] = -l * u, e[8] = c, e[1] = f + m * c, e[5] = d - _ * c, e[9] = -o * l, e[2] = _ - d * c, e[6] = m + f * c, e[10] = a * l;
      } else if (t.order === "YXZ") {
        let d = l * h, f = l * u, m = c * h, _ = c * u;
        e[0] = d + _ * o, e[4] = m * o - f, e[8] = a * c, e[1] = a * u, e[5] = a * h, e[9] = -o, e[2] = f * o - m, e[6] = _ + d * o, e[10] = a * l;
      } else if (t.order === "ZXY") {
        let d = l * h, f = l * u, m = c * h, _ = c * u;
        e[0] = d - _ * o, e[4] = -a * u, e[8] = m + f * o, e[1] = f + m * o, e[5] = a * h, e[9] = _ - d * o, e[2] = -a * c, e[6] = o, e[10] = a * l;
      } else if (t.order === "ZYX") {
        let d = a * h, f = a * u, m = o * h, _ = o * u;
        e[0] = l * h, e[4] = m * c - f, e[8] = d * c + _, e[1] = l * u, e[5] = _ * c + d, e[9] = f * c - m, e[2] = -c, e[6] = o * l, e[10] = a * l;
      } else if (t.order === "YZX") {
        let d = a * l, f = a * c, m = o * l, _ = o * c;
        e[0] = l * h, e[4] = _ - d * u, e[8] = m * u + f, e[1] = u, e[5] = a * h, e[9] = -o * h, e[2] = -c * h, e[6] = f * u + m, e[10] = d - _ * u;
      } else if (t.order === "XZY") {
        let d = a * l, f = a * c, m = o * l, _ = o * c;
        e[0] = l * h, e[4] = -u, e[8] = c * h, e[1] = d * u + _, e[5] = a * h, e[9] = f * u - m, e[2] = m * u - f, e[6] = o * h, e[10] = _ * u + d;
      }
      return e[3] = 0, e[7] = 0, e[11] = 0, e[12] = 0, e[13] = 0, e[14] = 0, e[15] = 1, this;
    }
    makeRotationFromQuaternion(t) {
      return this.compose(qm, t, Ym);
    }
    lookAt(t, e, n) {
      let i = this.elements;
      return $e.subVectors(t, e), $e.lengthSq() === 0 && ($e.z = 1), $e.normalize(), jn.crossVectors(n, $e), jn.lengthSq() === 0 && (Math.abs(n.z) === 1 ? $e.x += 0.0001 : $e.z += 0.0001, $e.normalize(), jn.crossVectors(n, $e)), jn.normalize(), sa.crossVectors($e, jn), i[0] = jn.x, i[4] = sa.x, i[8] = $e.x, i[1] = jn.y, i[5] = sa.y, i[9] = $e.y, i[2] = jn.z, i[6] = sa.z, i[10] = $e.z, this;
    }
    multiply(t) {
      return this.multiplyMatrices(this, t);
    }
    premultiply(t) {
      return this.multiplyMatrices(t, this);
    }
    multiplyMatrices(t, e) {
      let n = t.elements, i = e.elements, r = this.elements, a = n[0], o = n[4], l = n[8], c = n[12], h = n[1], u = n[5], d = n[9], f = n[13], m = n[2], _ = n[6], g = n[10], p = n[14], y = n[3], v = n[7], x = n[11], R = n[15], T = i[0], I = i[4], P = i[8], b = i[12], M = i[1], L = i[5], B = i[9], O = i[13], V = i[2], Z = i[6], H = i[10], et = i[14], G = i[3], lt = i[7], gt = i[11], bt = i[15];
      return r[0] = a * T + o * M + l * V + c * G, r[4] = a * I + o * L + l * Z + c * lt, r[8] = a * P + o * B + l * H + c * gt, r[12] = a * b + o * O + l * et + c * bt, r[1] = h * T + u * M + d * V + f * G, r[5] = h * I + u * L + d * Z + f * lt, r[9] = h * P + u * B + d * H + f * gt, r[13] = h * b + u * O + d * et + f * bt, r[2] = m * T + _ * M + g * V + p * G, r[6] = m * I + _ * L + g * Z + p * lt, r[10] = m * P + _ * B + g * H + p * gt, r[14] = m * b + _ * O + g * et + p * bt, r[3] = y * T + v * M + x * V + R * G, r[7] = y * I + v * L + x * Z + R * lt, r[11] = y * P + v * B + x * H + R * gt, r[15] = y * b + v * O + x * et + R * bt, this;
    }
    multiplyScalar(t) {
      let e = this.elements;
      return e[0] *= t, e[4] *= t, e[8] *= t, e[12] *= t, e[1] *= t, e[5] *= t, e[9] *= t, e[13] *= t, e[2] *= t, e[6] *= t, e[10] *= t, e[14] *= t, e[3] *= t, e[7] *= t, e[11] *= t, e[15] *= t, this;
    }
    determinant() {
      let t = this.elements, e = t[0], n = t[4], i = t[8], r = t[12], a = t[1], o = t[5], l = t[9], c = t[13], h = t[2], u = t[6], d = t[10], f = t[14], m = t[3], _ = t[7], g = t[11], p = t[15];
      return m * (+r * l * u - i * c * u - r * o * d + n * c * d + i * o * f - n * l * f) + _ * (+e * l * f - e * c * d + r * a * d - i * a * f + i * c * h - r * l * h) + g * (+e * c * u - e * o * f - r * a * u + n * a * f + r * o * h - n * c * h) + p * (-i * o * h - e * l * u + e * o * d + i * a * u - n * a * d + n * l * h);
    }
    transpose() {
      let t = this.elements, e;
      return e = t[1], t[1] = t[4], t[4] = e, e = t[2], t[2] = t[8], t[8] = e, e = t[6], t[6] = t[9], t[9] = e, e = t[3], t[3] = t[12], t[12] = e, e = t[7], t[7] = t[13], t[13] = e, e = t[11], t[11] = t[14], t[14] = e, this;
    }
    setPosition(t, e, n) {
      let i = this.elements;
      return t.isVector3 ? (i[12] = t.x, i[13] = t.y, i[14] = t.z) : (i[12] = t, i[13] = e, i[14] = n), this;
    }
    invert() {
      let t = this.elements, e = t[0], n = t[1], i = t[2], r = t[3], a = t[4], o = t[5], l = t[6], c = t[7], h = t[8], u = t[9], d = t[10], f = t[11], m = t[12], _ = t[13], g = t[14], p = t[15], y = u * g * c - _ * d * c + _ * l * f - o * g * f - u * l * p + o * d * p, v = m * d * c - h * g * c - m * l * f + a * g * f + h * l * p - a * d * p, x = h * _ * c - m * u * c + m * o * f - a * _ * f - h * o * p + a * u * p, R = m * u * l - h * _ * l - m * o * d + a * _ * d + h * o * g - a * u * g, T = e * y + n * v + i * x + r * R;
      if (T === 0)
        return this.set(0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0);
      let I = 1 / T;
      return t[0] = y * I, t[1] = (_ * d * r - u * g * r - _ * i * f + n * g * f + u * i * p - n * d * p) * I, t[2] = (o * g * r - _ * l * r + _ * i * c - n * g * c - o * i * p + n * l * p) * I, t[3] = (u * l * r - o * d * r - u * i * c + n * d * c + o * i * f - n * l * f) * I, t[4] = v * I, t[5] = (h * g * r - m * d * r + m * i * f - e * g * f - h * i * p + e * d * p) * I, t[6] = (m * l * r - a * g * r - m * i * c + e * g * c + a * i * p - e * l * p) * I, t[7] = (a * d * r - h * l * r + h * i * c - e * d * c - a * i * f + e * l * f) * I, t[8] = x * I, t[9] = (m * u * r - h * _ * r - m * n * f + e * _ * f + h * n * p - e * u * p) * I, t[10] = (a * _ * r - m * o * r + m * n * c - e * _ * c - a * n * p + e * o * p) * I, t[11] = (h * o * r - a * u * r - h * n * c + e * u * c + a * n * f - e * o * f) * I, t[12] = R * I, t[13] = (h * _ * i - m * u * i + m * n * d - e * _ * d - h * n * g + e * u * g) * I, t[14] = (m * o * i - a * _ * i - m * n * l + e * _ * l + a * n * g - e * o * g) * I, t[15] = (a * u * i - h * o * i + h * n * l - e * u * l - a * n * d + e * o * d) * I, this;
    }
    scale(t) {
      let e = this.elements, n = t.x, i = t.y, r = t.z;
      return e[0] *= n, e[4] *= i, e[8] *= r, e[1] *= n, e[5] *= i, e[9] *= r, e[2] *= n, e[6] *= i, e[10] *= r, e[3] *= n, e[7] *= i, e[11] *= r, this;
    }
    getMaxScaleOnAxis() {
      let t = this.elements, e = t[0] * t[0] + t[1] * t[1] + t[2] * t[2], n = t[4] * t[4] + t[5] * t[5] + t[6] * t[6], i = t[8] * t[8] + t[9] * t[9] + t[10] * t[10];
      return Math.sqrt(Math.max(e, n, i));
    }
    makeTranslation(t, e, n) {
      return t.isVector3 ? this.set(1, 0, 0, t.x, 0, 1, 0, t.y, 0, 0, 1, t.z, 0, 0, 0, 1) : this.set(1, 0, 0, t, 0, 1, 0, e, 0, 0, 1, n, 0, 0, 0, 1), this;
    }
    makeRotationX(t) {
      let e = Math.cos(t), n = Math.sin(t);
      return this.set(1, 0, 0, 0, 0, e, -n, 0, 0, n, e, 0, 0, 0, 0, 1), this;
    }
    makeRotationY(t) {
      let e = Math.cos(t), n = Math.sin(t);
      return this.set(e, 0, n, 0, 0, 1, 0, 0, -n, 0, e, 0, 0, 0, 0, 1), this;
    }
    makeRotationZ(t) {
      let e = Math.cos(t), n = Math.sin(t);
      return this.set(e, -n, 0, 0, n, e, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1), this;
    }
    makeRotationAxis(t, e) {
      let n = Math.cos(e), i = Math.sin(e), r = 1 - n, a = t.x, o = t.y, l = t.z, c = r * a, h = r * o;
      return this.set(c * a + n, c * o - i * l, c * l + i * o, 0, c * o + i * l, h * o + n, h * l - i * a, 0, c * l - i * o, h * l + i * a, r * l * l + n, 0, 0, 0, 0, 1), this;
    }
    makeScale(t, e, n) {
      return this.set(t, 0, 0, 0, 0, e, 0, 0, 0, 0, n, 0, 0, 0, 0, 1), this;
    }
    makeShear(t, e, n, i, r, a) {
      return this.set(1, n, r, 0, t, 1, a, 0, e, i, 1, 0, 0, 0, 0, 1), this;
    }
    compose(t, e, n) {
      let i = this.elements, r = e._x, a = e._y, o = e._z, l = e._w, c = r + r, h = a + a, u = o + o, d = r * c, f = r * h, m = r * u, _ = a * h, g = a * u, p = o * u, y = l * c, v = l * h, x = l * u, R = n.x, T = n.y, I = n.z;
      return i[0] = (1 - (_ + p)) * R, i[1] = (f + x) * R, i[2] = (m - v) * R, i[3] = 0, i[4] = (f - x) * T, i[5] = (1 - (d + p)) * T, i[6] = (g + y) * T, i[7] = 0, i[8] = (m + v) * I, i[9] = (g - y) * I, i[10] = (1 - (d + _)) * I, i[11] = 0, i[12] = t.x, i[13] = t.y, i[14] = t.z, i[15] = 1, this;
    }
    decompose(t, e, n) {
      let i = this.elements, r = es.set(i[0], i[1], i[2]).length(), a = es.set(i[4], i[5], i[6]).length(), o = es.set(i[8], i[9], i[10]).length();
      this.determinant() < 0 && (r = -r), t.x = i[12], t.y = i[13], t.z = i[14], pn.copy(this);
      let c = 1 / r, h = 1 / a, u = 1 / o;
      return pn.elements[0] *= c, pn.elements[1] *= c, pn.elements[2] *= c, pn.elements[4] *= h, pn.elements[5] *= h, pn.elements[6] *= h, pn.elements[8] *= u, pn.elements[9] *= u, pn.elements[10] *= u, e.setFromRotationMatrix(pn), n.x = r, n.y = a, n.z = o, this;
    }
    makePerspective(t, e, n, i, r, a, o = on) {
      let l = this.elements, c = 2 * r / (e - t), h = 2 * r / (n - i), u = (e + t) / (e - t), d = (n + i) / (n - i), f, m;
      if (o === on)
        f = -(a + r) / (a - r), m = -2 * a * r / (a - r);
      else if (o === ur)
        f = -a / (a - r), m = -a * r / (a - r);
      else
        throw new Error("THREE.Matrix4.makePerspective(): Invalid coordinate system: " + o);
      return l[0] = c, l[4] = 0, l[8] = u, l[12] = 0, l[1] = 0, l[5] = h, l[9] = d, l[13] = 0, l[2] = 0, l[6] = 0, l[10] = f, l[14] = m, l[3] = 0, l[7] = 0, l[11] = -1, l[15] = 0, this;
    }
    makeOrthographic(t, e, n, i, r, a, o = on) {
      let l = this.elements, c = 1 / (e - t), h = 1 / (n - i), u = 1 / (a - r), d = (e + t) * c, f = (n + i) * h, m, _;
      if (o === on)
        m = (a + r) * u, _ = -2 * u;
      else if (o === ur)
        m = r * u, _ = -1 * u;
      else
        throw new Error("THREE.Matrix4.makeOrthographic(): Invalid coordinate system: " + o);
      return l[0] = 2 * c, l[4] = 0, l[8] = 0, l[12] = -d, l[1] = 0, l[5] = 2 * h, l[9] = 0, l[13] = -f, l[2] = 0, l[6] = 0, l[10] = _, l[14] = -m, l[3] = 0, l[7] = 0, l[11] = 0, l[15] = 1, this;
    }
    equals(t) {
      let e = this.elements, n = t.elements;
      for (let i = 0;i < 16; i++)
        if (e[i] !== n[i])
          return false;
      return true;
    }
    fromArray(t, e = 0) {
      for (let n = 0;n < 16; n++)
        this.elements[n] = t[n + e];
      return this;
    }
    toArray(t = [], e = 0) {
      let n = this.elements;
      return t[e] = n[0], t[e + 1] = n[1], t[e + 2] = n[2], t[e + 3] = n[3], t[e + 4] = n[4], t[e + 5] = n[5], t[e + 6] = n[6], t[e + 7] = n[7], t[e + 8] = n[8], t[e + 9] = n[9], t[e + 10] = n[10], t[e + 11] = n[11], t[e + 12] = n[12], t[e + 13] = n[13], t[e + 14] = n[14], t[e + 15] = n[15], t;
    }
  };
  var es = new w;
  var pn = new Ft;
  var qm = new w(0, 0, 0);
  var Ym = new w(1, 1, 1);
  var jn = new w;
  var sa = new w;
  var $e = new w;
  var Zu = new Ft;
  var Ju = new Ue;
  var je = class s7 {
    constructor(t = 0, e = 0, n = 0, i = s7.DEFAULT_ORDER) {
      this.isEuler = true, this._x = t, this._y = e, this._z = n, this._order = i;
    }
    get x() {
      return this._x;
    }
    set x(t) {
      this._x = t, this._onChangeCallback();
    }
    get y() {
      return this._y;
    }
    set y(t) {
      this._y = t, this._onChangeCallback();
    }
    get z() {
      return this._z;
    }
    set z(t) {
      this._z = t, this._onChangeCallback();
    }
    get order() {
      return this._order;
    }
    set order(t) {
      this._order = t, this._onChangeCallback();
    }
    set(t, e, n, i = this._order) {
      return this._x = t, this._y = e, this._z = n, this._order = i, this._onChangeCallback(), this;
    }
    clone() {
      return new this.constructor(this._x, this._y, this._z, this._order);
    }
    copy(t) {
      return this._x = t._x, this._y = t._y, this._z = t._z, this._order = t._order, this._onChangeCallback(), this;
    }
    setFromRotationMatrix(t, e = this._order, n = true) {
      let i = t.elements, r = i[0], a = i[4], o = i[8], l = i[1], c = i[5], h = i[9], u = i[2], d = i[6], f = i[10];
      switch (e) {
        case "XYZ":
          this._y = Math.asin(kt(o, -1, 1)), Math.abs(o) < 0.9999999 ? (this._x = Math.atan2(-h, f), this._z = Math.atan2(-a, r)) : (this._x = Math.atan2(d, c), this._z = 0);
          break;
        case "YXZ":
          this._x = Math.asin(-kt(h, -1, 1)), Math.abs(h) < 0.9999999 ? (this._y = Math.atan2(o, f), this._z = Math.atan2(l, c)) : (this._y = Math.atan2(-u, r), this._z = 0);
          break;
        case "ZXY":
          this._x = Math.asin(kt(d, -1, 1)), Math.abs(d) < 0.9999999 ? (this._y = Math.atan2(-u, f), this._z = Math.atan2(-a, c)) : (this._y = 0, this._z = Math.atan2(l, r));
          break;
        case "ZYX":
          this._y = Math.asin(-kt(u, -1, 1)), Math.abs(u) < 0.9999999 ? (this._x = Math.atan2(d, f), this._z = Math.atan2(l, r)) : (this._x = 0, this._z = Math.atan2(-a, c));
          break;
        case "YZX":
          this._z = Math.asin(kt(l, -1, 1)), Math.abs(l) < 0.9999999 ? (this._x = Math.atan2(-h, c), this._y = Math.atan2(-u, r)) : (this._x = 0, this._y = Math.atan2(o, f));
          break;
        case "XZY":
          this._z = Math.asin(-kt(a, -1, 1)), Math.abs(a) < 0.9999999 ? (this._x = Math.atan2(d, c), this._y = Math.atan2(o, r)) : (this._x = Math.atan2(-h, f), this._y = 0);
          break;
        default:
          console.warn("THREE.Euler: .setFromRotationMatrix() encountered an unknown order: " + e);
      }
      return this._order = e, n === true && this._onChangeCallback(), this;
    }
    setFromQuaternion(t, e, n) {
      return Zu.makeRotationFromQuaternion(t), this.setFromRotationMatrix(Zu, e, n);
    }
    setFromVector3(t, e = this._order) {
      return this.set(t.x, t.y, t.z, e);
    }
    reorder(t) {
      return Ju.setFromEuler(this), this.setFromQuaternion(Ju, t);
    }
    equals(t) {
      return t._x === this._x && t._y === this._y && t._z === this._z && t._order === this._order;
    }
    fromArray(t) {
      return this._x = t[0], this._y = t[1], this._z = t[2], t[3] !== undefined && (this._order = t[3]), this._onChangeCallback(), this;
    }
    toArray(t = [], e = 0) {
      return t[e] = this._x, t[e + 1] = this._y, t[e + 2] = this._z, t[e + 3] = this._order, t;
    }
    _onChange(t) {
      return this._onChangeCallback = t, this;
    }
    _onChangeCallback() {}
    *[Symbol.iterator]() {
      yield this._x, yield this._y, yield this._z, yield this._order;
    }
  };
  je.DEFAULT_ORDER = "XYZ";
  var Ms = class {
    constructor() {
      this.mask = 1;
    }
    set(t) {
      this.mask = (1 << t | 0) >>> 0;
    }
    enable(t) {
      this.mask |= 1 << t | 0;
    }
    enableAll() {
      this.mask = -1;
    }
    toggle(t) {
      this.mask ^= 1 << t | 0;
    }
    disable(t) {
      this.mask &= ~(1 << t | 0);
    }
    disableAll() {
      this.mask = 0;
    }
    test(t) {
      return (this.mask & t.mask) !== 0;
    }
    isEnabled(t) {
      return (this.mask & (1 << t | 0)) !== 0;
    }
  };
  var Zm = 0;
  var $u = new w;
  var ns = new Ue;
  var Nn = new Ft;
  var ra = new w;
  var Ws = new w;
  var Jm = new w;
  var $m = new Ue;
  var Ku = new w(1, 0, 0);
  var Qu = new w(0, 1, 0);
  var ju = new w(0, 0, 1);
  var td = { type: "added" };
  var Km = { type: "removed" };
  var is = { type: "childadded", child: null };
  var lc = { type: "childremoved", child: null };
  var ne = class s8 extends cn {
    constructor() {
      super(), this.isObject3D = true, Object.defineProperty(this, "id", { value: Zm++ }), this.uuid = Qe(), this.name = "", this.type = "Object3D", this.parent = null, this.children = [], this.up = s8.DEFAULT_UP.clone();
      let t = new w, e = new je, n = new Ue, i = new w(1, 1, 1);
      function r() {
        n.setFromEuler(e, false);
      }
      function a() {
        e.setFromQuaternion(n, undefined, false);
      }
      e._onChange(r), n._onChange(a), Object.defineProperties(this, { position: { configurable: true, enumerable: true, value: t }, rotation: { configurable: true, enumerable: true, value: e }, quaternion: { configurable: true, enumerable: true, value: n }, scale: { configurable: true, enumerable: true, value: i }, modelViewMatrix: { value: new Ft }, normalMatrix: { value: new Gt } }), this.matrix = new Ft, this.matrixWorld = new Ft, this.matrixAutoUpdate = s8.DEFAULT_MATRIX_AUTO_UPDATE, this.matrixWorldAutoUpdate = s8.DEFAULT_MATRIX_WORLD_AUTO_UPDATE, this.matrixWorldNeedsUpdate = false, this.layers = new Ms, this.visible = true, this.castShadow = false, this.receiveShadow = false, this.frustumCulled = true, this.renderOrder = 0, this.animations = [], this.customDepthMaterial = undefined, this.customDistanceMaterial = undefined, this.userData = {};
    }
    onBeforeShadow() {}
    onAfterShadow() {}
    onBeforeRender() {}
    onAfterRender() {}
    applyMatrix4(t) {
      this.matrixAutoUpdate && this.updateMatrix(), this.matrix.premultiply(t), this.matrix.decompose(this.position, this.quaternion, this.scale);
    }
    applyQuaternion(t) {
      return this.quaternion.premultiply(t), this;
    }
    setRotationFromAxisAngle(t, e) {
      this.quaternion.setFromAxisAngle(t, e);
    }
    setRotationFromEuler(t) {
      this.quaternion.setFromEuler(t, true);
    }
    setRotationFromMatrix(t) {
      this.quaternion.setFromRotationMatrix(t);
    }
    setRotationFromQuaternion(t) {
      this.quaternion.copy(t);
    }
    rotateOnAxis(t, e) {
      return ns.setFromAxisAngle(t, e), this.quaternion.multiply(ns), this;
    }
    rotateOnWorldAxis(t, e) {
      return ns.setFromAxisAngle(t, e), this.quaternion.premultiply(ns), this;
    }
    rotateX(t) {
      return this.rotateOnAxis(Ku, t);
    }
    rotateY(t) {
      return this.rotateOnAxis(Qu, t);
    }
    rotateZ(t) {
      return this.rotateOnAxis(ju, t);
    }
    translateOnAxis(t, e) {
      return $u.copy(t).applyQuaternion(this.quaternion), this.position.add($u.multiplyScalar(e)), this;
    }
    translateX(t) {
      return this.translateOnAxis(Ku, t);
    }
    translateY(t) {
      return this.translateOnAxis(Qu, t);
    }
    translateZ(t) {
      return this.translateOnAxis(ju, t);
    }
    localToWorld(t) {
      return this.updateWorldMatrix(true, false), t.applyMatrix4(this.matrixWorld);
    }
    worldToLocal(t) {
      return this.updateWorldMatrix(true, false), t.applyMatrix4(Nn.copy(this.matrixWorld).invert());
    }
    lookAt(t, e, n) {
      t.isVector3 ? ra.copy(t) : ra.set(t, e, n);
      let i = this.parent;
      this.updateWorldMatrix(true, false), Ws.setFromMatrixPosition(this.matrixWorld), this.isCamera || this.isLight ? Nn.lookAt(Ws, ra, this.up) : Nn.lookAt(ra, Ws, this.up), this.quaternion.setFromRotationMatrix(Nn), i && (Nn.extractRotation(i.matrixWorld), ns.setFromRotationMatrix(Nn), this.quaternion.premultiply(ns.invert()));
    }
    add(t) {
      if (arguments.length > 1) {
        for (let e = 0;e < arguments.length; e++)
          this.add(arguments[e]);
        return this;
      }
      return t === this ? (console.error("THREE.Object3D.add: object can't be added as a child of itself.", t), this) : (t && t.isObject3D ? (t.removeFromParent(), t.parent = this, this.children.push(t), t.dispatchEvent(td), is.child = t, this.dispatchEvent(is), is.child = null) : console.error("THREE.Object3D.add: object not an instance of THREE.Object3D.", t), this);
    }
    remove(t) {
      if (arguments.length > 1) {
        for (let n = 0;n < arguments.length; n++)
          this.remove(arguments[n]);
        return this;
      }
      let e = this.children.indexOf(t);
      return e !== -1 && (t.parent = null, this.children.splice(e, 1), t.dispatchEvent(Km), lc.child = t, this.dispatchEvent(lc), lc.child = null), this;
    }
    removeFromParent() {
      let t = this.parent;
      return t !== null && t.remove(this), this;
    }
    clear() {
      return this.remove(...this.children);
    }
    attach(t) {
      return this.updateWorldMatrix(true, false), Nn.copy(this.matrixWorld).invert(), t.parent !== null && (t.parent.updateWorldMatrix(true, false), Nn.multiply(t.parent.matrixWorld)), t.applyMatrix4(Nn), t.removeFromParent(), t.parent = this, this.children.push(t), t.updateWorldMatrix(false, true), t.dispatchEvent(td), is.child = t, this.dispatchEvent(is), is.child = null, this;
    }
    getObjectById(t) {
      return this.getObjectByProperty("id", t);
    }
    getObjectByName(t) {
      return this.getObjectByProperty("name", t);
    }
    getObjectByProperty(t, e) {
      if (this[t] === e)
        return this;
      for (let n = 0, i = this.children.length;n < i; n++) {
        let a = this.children[n].getObjectByProperty(t, e);
        if (a !== undefined)
          return a;
      }
    }
    getObjectsByProperty(t, e, n = []) {
      this[t] === e && n.push(this);
      let i = this.children;
      for (let r = 0, a = i.length;r < a; r++)
        i[r].getObjectsByProperty(t, e, n);
      return n;
    }
    getWorldPosition(t) {
      return this.updateWorldMatrix(true, false), t.setFromMatrixPosition(this.matrixWorld);
    }
    getWorldQuaternion(t) {
      return this.updateWorldMatrix(true, false), this.matrixWorld.decompose(Ws, t, Jm), t;
    }
    getWorldScale(t) {
      return this.updateWorldMatrix(true, false), this.matrixWorld.decompose(Ws, $m, t), t;
    }
    getWorldDirection(t) {
      this.updateWorldMatrix(true, false);
      let e = this.matrixWorld.elements;
      return t.set(e[8], e[9], e[10]).normalize();
    }
    raycast() {}
    traverse(t) {
      t(this);
      let e = this.children;
      for (let n = 0, i = e.length;n < i; n++)
        e[n].traverse(t);
    }
    traverseVisible(t) {
      if (this.visible === false)
        return;
      t(this);
      let e = this.children;
      for (let n = 0, i = e.length;n < i; n++)
        e[n].traverseVisible(t);
    }
    traverseAncestors(t) {
      let e = this.parent;
      e !== null && (t(e), e.traverseAncestors(t));
    }
    updateMatrix() {
      this.matrix.compose(this.position, this.quaternion, this.scale), this.matrixWorldNeedsUpdate = true;
    }
    updateMatrixWorld(t) {
      this.matrixAutoUpdate && this.updateMatrix(), (this.matrixWorldNeedsUpdate || t) && (this.matrixWorldAutoUpdate === true && (this.parent === null ? this.matrixWorld.copy(this.matrix) : this.matrixWorld.multiplyMatrices(this.parent.matrixWorld, this.matrix)), this.matrixWorldNeedsUpdate = false, t = true);
      let e = this.children;
      for (let n = 0, i = e.length;n < i; n++)
        e[n].updateMatrixWorld(t);
    }
    updateWorldMatrix(t, e) {
      let n = this.parent;
      if (t === true && n !== null && n.updateWorldMatrix(true, false), this.matrixAutoUpdate && this.updateMatrix(), this.matrixWorldAutoUpdate === true && (this.parent === null ? this.matrixWorld.copy(this.matrix) : this.matrixWorld.multiplyMatrices(this.parent.matrixWorld, this.matrix)), e === true) {
        let i = this.children;
        for (let r = 0, a = i.length;r < a; r++)
          i[r].updateWorldMatrix(false, true);
      }
    }
    toJSON(t) {
      let e = t === undefined || typeof t == "string", n = {};
      e && (t = { geometries: {}, materials: {}, textures: {}, images: {}, shapes: {}, skeletons: {}, animations: {}, nodes: {} }, n.metadata = { version: 4.7, type: "Object", generator: "Object3D.toJSON" });
      let i = {};
      i.uuid = this.uuid, i.type = this.type, this.name !== "" && (i.name = this.name), this.castShadow === true && (i.castShadow = true), this.receiveShadow === true && (i.receiveShadow = true), this.visible === false && (i.visible = false), this.frustumCulled === false && (i.frustumCulled = false), this.renderOrder !== 0 && (i.renderOrder = this.renderOrder), Object.keys(this.userData).length > 0 && (i.userData = this.userData), i.layers = this.layers.mask, i.matrix = this.matrix.toArray(), i.up = this.up.toArray(), this.matrixAutoUpdate === false && (i.matrixAutoUpdate = false), this.isInstancedMesh && (i.type = "InstancedMesh", i.count = this.count, i.instanceMatrix = this.instanceMatrix.toJSON(), this.instanceColor !== null && (i.instanceColor = this.instanceColor.toJSON())), this.isBatchedMesh && (i.type = "BatchedMesh", i.perObjectFrustumCulled = this.perObjectFrustumCulled, i.sortObjects = this.sortObjects, i.drawRanges = this._drawRanges, i.reservedRanges = this._reservedRanges, i.geometryInfo = this._geometryInfo.map((o) => ({ ...o, boundingBox: o.boundingBox ? o.boundingBox.toJSON() : undefined, boundingSphere: o.boundingSphere ? o.boundingSphere.toJSON() : undefined })), i.instanceInfo = this._instanceInfo.map((o) => ({ ...o })), i.availableInstanceIds = this._availableInstanceIds.slice(), i.availableGeometryIds = this._availableGeometryIds.slice(), i.nextIndexStart = this._nextIndexStart, i.nextVertexStart = this._nextVertexStart, i.geometryCount = this._geometryCount, i.maxInstanceCount = this._maxInstanceCount, i.maxVertexCount = this._maxVertexCount, i.maxIndexCount = this._maxIndexCount, i.geometryInitialized = this._geometryInitialized, i.matricesTexture = this._matricesTexture.toJSON(t), i.indirectTexture = this._indirectTexture.toJSON(t), this._colorsTexture !== null && (i.colorsTexture = this._colorsTexture.toJSON(t)), this.boundingSphere !== null && (i.boundingSphere = this.boundingSphere.toJSON()), this.boundingBox !== null && (i.boundingBox = this.boundingBox.toJSON()));
      function r(o, l) {
        return o[l.uuid] === undefined && (o[l.uuid] = l.toJSON(t)), l.uuid;
      }
      if (this.isScene)
        this.background && (this.background.isColor ? i.background = this.background.toJSON() : this.background.isTexture && (i.background = this.background.toJSON(t).uuid)), this.environment && this.environment.isTexture && this.environment.isRenderTargetTexture !== true && (i.environment = this.environment.toJSON(t).uuid);
      else if (this.isMesh || this.isLine || this.isPoints) {
        i.geometry = r(t.geometries, this.geometry);
        let o = this.geometry.parameters;
        if (o !== undefined && o.shapes !== undefined) {
          let l = o.shapes;
          if (Array.isArray(l))
            for (let c = 0, h = l.length;c < h; c++) {
              let u = l[c];
              r(t.shapes, u);
            }
          else
            r(t.shapes, l);
        }
      }
      if (this.isSkinnedMesh && (i.bindMode = this.bindMode, i.bindMatrix = this.bindMatrix.toArray(), this.skeleton !== undefined && (r(t.skeletons, this.skeleton), i.skeleton = this.skeleton.uuid)), this.material !== undefined)
        if (Array.isArray(this.material)) {
          let o = [];
          for (let l = 0, c = this.material.length;l < c; l++)
            o.push(r(t.materials, this.material[l]));
          i.material = o;
        } else
          i.material = r(t.materials, this.material);
      if (this.children.length > 0) {
        i.children = [];
        for (let o = 0;o < this.children.length; o++)
          i.children.push(this.children[o].toJSON(t).object);
      }
      if (this.animations.length > 0) {
        i.animations = [];
        for (let o = 0;o < this.animations.length; o++) {
          let l = this.animations[o];
          i.animations.push(r(t.animations, l));
        }
      }
      if (e) {
        let o = a(t.geometries), l = a(t.materials), c = a(t.textures), h = a(t.images), u = a(t.shapes), d = a(t.skeletons), f = a(t.animations), m = a(t.nodes);
        o.length > 0 && (n.geometries = o), l.length > 0 && (n.materials = l), c.length > 0 && (n.textures = c), h.length > 0 && (n.images = h), u.length > 0 && (n.shapes = u), d.length > 0 && (n.skeletons = d), f.length > 0 && (n.animations = f), m.length > 0 && (n.nodes = m);
      }
      return n.object = i, n;
      function a(o) {
        let l = [];
        for (let c in o) {
          let h = o[c];
          delete h.metadata, l.push(h);
        }
        return l;
      }
    }
    clone(t) {
      return new this.constructor().copy(this, t);
    }
    copy(t, e = true) {
      if (this.name = t.name, this.up.copy(t.up), this.position.copy(t.position), this.rotation.order = t.rotation.order, this.quaternion.copy(t.quaternion), this.scale.copy(t.scale), this.matrix.copy(t.matrix), this.matrixWorld.copy(t.matrixWorld), this.matrixAutoUpdate = t.matrixAutoUpdate, this.matrixWorldAutoUpdate = t.matrixWorldAutoUpdate, this.matrixWorldNeedsUpdate = t.matrixWorldNeedsUpdate, this.layers.mask = t.layers.mask, this.visible = t.visible, this.castShadow = t.castShadow, this.receiveShadow = t.receiveShadow, this.frustumCulled = t.frustumCulled, this.renderOrder = t.renderOrder, this.animations = t.animations.slice(), this.userData = JSON.parse(JSON.stringify(t.userData)), e === true)
        for (let n = 0;n < t.children.length; n++) {
          let i = t.children[n];
          this.add(i.clone());
        }
      return this;
    }
  };
  ne.DEFAULT_UP = new w(0, 1, 0);
  ne.DEFAULT_MATRIX_AUTO_UPDATE = true;
  ne.DEFAULT_MATRIX_WORLD_AUTO_UPDATE = true;
  var mn = new w;
  var Fn = new w;
  var cc = new w;
  var On = new w;
  var ss = new w;
  var rs = new w;
  var ed = new w;
  var hc = new w;
  var uc = new w;
  var dc = new w;
  var fc = new te;
  var pc = new te;
  var mc = new te;
  var Sn = class s9 {
    constructor(t = new w, e = new w, n = new w) {
      this.a = t, this.b = e, this.c = n;
    }
    static getNormal(t, e, n, i) {
      i.subVectors(n, e), mn.subVectors(t, e), i.cross(mn);
      let r = i.lengthSq();
      return r > 0 ? i.multiplyScalar(1 / Math.sqrt(r)) : i.set(0, 0, 0);
    }
    static getBarycoord(t, e, n, i, r) {
      mn.subVectors(i, e), Fn.subVectors(n, e), cc.subVectors(t, e);
      let a = mn.dot(mn), o = mn.dot(Fn), l = mn.dot(cc), c = Fn.dot(Fn), h = Fn.dot(cc), u = a * c - o * o;
      if (u === 0)
        return r.set(0, 0, 0), null;
      let d = 1 / u, f = (c * l - o * h) * d, m = (a * h - o * l) * d;
      return r.set(1 - f - m, m, f);
    }
    static containsPoint(t, e, n, i) {
      return this.getBarycoord(t, e, n, i, On) === null ? false : On.x >= 0 && On.y >= 0 && On.x + On.y <= 1;
    }
    static getInterpolation(t, e, n, i, r, a, o, l) {
      return this.getBarycoord(t, e, n, i, On) === null ? (l.x = 0, l.y = 0, ("z" in l) && (l.z = 0), ("w" in l) && (l.w = 0), null) : (l.setScalar(0), l.addScaledVector(r, On.x), l.addScaledVector(a, On.y), l.addScaledVector(o, On.z), l);
    }
    static getInterpolatedAttribute(t, e, n, i, r, a) {
      return fc.setScalar(0), pc.setScalar(0), mc.setScalar(0), fc.fromBufferAttribute(t, e), pc.fromBufferAttribute(t, n), mc.fromBufferAttribute(t, i), a.setScalar(0), a.addScaledVector(fc, r.x), a.addScaledVector(pc, r.y), a.addScaledVector(mc, r.z), a;
    }
    static isFrontFacing(t, e, n, i) {
      return mn.subVectors(n, e), Fn.subVectors(t, e), mn.cross(Fn).dot(i) < 0;
    }
    set(t, e, n) {
      return this.a.copy(t), this.b.copy(e), this.c.copy(n), this;
    }
    setFromPointsAndIndices(t, e, n, i) {
      return this.a.copy(t[e]), this.b.copy(t[n]), this.c.copy(t[i]), this;
    }
    setFromAttributeAndIndices(t, e, n, i) {
      return this.a.fromBufferAttribute(t, e), this.b.fromBufferAttribute(t, n), this.c.fromBufferAttribute(t, i), this;
    }
    clone() {
      return new this.constructor().copy(this);
    }
    copy(t) {
      return this.a.copy(t.a), this.b.copy(t.b), this.c.copy(t.c), this;
    }
    getArea() {
      return mn.subVectors(this.c, this.b), Fn.subVectors(this.a, this.b), mn.cross(Fn).length() * 0.5;
    }
    getMidpoint(t) {
      return t.addVectors(this.a, this.b).add(this.c).multiplyScalar(1 / 3);
    }
    getNormal(t) {
      return s9.getNormal(this.a, this.b, this.c, t);
    }
    getPlane(t) {
      return t.setFromCoplanarPoints(this.a, this.b, this.c);
    }
    getBarycoord(t, e) {
      return s9.getBarycoord(t, this.a, this.b, this.c, e);
    }
    getInterpolation(t, e, n, i, r) {
      return s9.getInterpolation(t, this.a, this.b, this.c, e, n, i, r);
    }
    containsPoint(t) {
      return s9.containsPoint(t, this.a, this.b, this.c);
    }
    isFrontFacing(t) {
      return s9.isFrontFacing(this.a, this.b, this.c, t);
    }
    intersectsBox(t) {
      return t.intersectsTriangle(this);
    }
    closestPointToPoint(t, e) {
      let n = this.a, i = this.b, r = this.c, a, o;
      ss.subVectors(i, n), rs.subVectors(r, n), hc.subVectors(t, n);
      let l = ss.dot(hc), c = rs.dot(hc);
      if (l <= 0 && c <= 0)
        return e.copy(n);
      uc.subVectors(t, i);
      let h = ss.dot(uc), u = rs.dot(uc);
      if (h >= 0 && u <= h)
        return e.copy(i);
      let d = l * u - h * c;
      if (d <= 0 && l >= 0 && h <= 0)
        return a = l / (l - h), e.copy(n).addScaledVector(ss, a);
      dc.subVectors(t, r);
      let f = ss.dot(dc), m = rs.dot(dc);
      if (m >= 0 && f <= m)
        return e.copy(r);
      let _ = f * c - l * m;
      if (_ <= 0 && c >= 0 && m <= 0)
        return o = c / (c - m), e.copy(n).addScaledVector(rs, o);
      let g = h * m - f * u;
      if (g <= 0 && u - h >= 0 && f - m >= 0)
        return ed.subVectors(r, i), o = (u - h) / (u - h + (f - m)), e.copy(i).addScaledVector(ed, o);
      let p = 1 / (g + _ + d);
      return a = _ * p, o = d * p, e.copy(n).addScaledVector(ss, a).addScaledVector(rs, o);
    }
    equals(t) {
      return t.a.equals(this.a) && t.b.equals(this.b) && t.c.equals(this.c);
    }
  };
  var qf = { aliceblue: 15792383, antiquewhite: 16444375, aqua: 65535, aquamarine: 8388564, azure: 15794175, beige: 16119260, bisque: 16770244, black: 0, blanchedalmond: 16772045, blue: 255, blueviolet: 9055202, brown: 10824234, burlywood: 14596231, cadetblue: 6266528, chartreuse: 8388352, chocolate: 13789470, coral: 16744272, cornflowerblue: 6591981, cornsilk: 16775388, crimson: 14423100, cyan: 65535, darkblue: 139, darkcyan: 35723, darkgoldenrod: 12092939, darkgray: 11119017, darkgreen: 25600, darkgrey: 11119017, darkkhaki: 12433259, darkmagenta: 9109643, darkolivegreen: 5597999, darkorange: 16747520, darkorchid: 10040012, darkred: 9109504, darksalmon: 15308410, darkseagreen: 9419919, darkslateblue: 4734347, darkslategray: 3100495, darkslategrey: 3100495, darkturquoise: 52945, darkviolet: 9699539, deeppink: 16716947, deepskyblue: 49151, dimgray: 6908265, dimgrey: 6908265, dodgerblue: 2003199, firebrick: 11674146, floralwhite: 16775920, forestgreen: 2263842, fuchsia: 16711935, gainsboro: 14474460, ghostwhite: 16316671, gold: 16766720, goldenrod: 14329120, gray: 8421504, green: 32768, greenyellow: 11403055, grey: 8421504, honeydew: 15794160, hotpink: 16738740, indianred: 13458524, indigo: 4915330, ivory: 16777200, khaki: 15787660, lavender: 15132410, lavenderblush: 16773365, lawngreen: 8190976, lemonchiffon: 16775885, lightblue: 11393254, lightcoral: 15761536, lightcyan: 14745599, lightgoldenrodyellow: 16448210, lightgray: 13882323, lightgreen: 9498256, lightgrey: 13882323, lightpink: 16758465, lightsalmon: 16752762, lightseagreen: 2142890, lightskyblue: 8900346, lightslategray: 7833753, lightslategrey: 7833753, lightsteelblue: 11584734, lightyellow: 16777184, lime: 65280, limegreen: 3329330, linen: 16445670, magenta: 16711935, maroon: 8388608, mediumaquamarine: 6737322, mediumblue: 205, mediumorchid: 12211667, mediumpurple: 9662683, mediumseagreen: 3978097, mediumslateblue: 8087790, mediumspringgreen: 64154, mediumturquoise: 4772300, mediumvioletred: 13047173, midnightblue: 1644912, mintcream: 16121850, mistyrose: 16770273, moccasin: 16770229, navajowhite: 16768685, navy: 128, oldlace: 16643558, olive: 8421376, olivedrab: 7048739, orange: 16753920, orangered: 16729344, orchid: 14315734, palegoldenrod: 15657130, palegreen: 10025880, paleturquoise: 11529966, palevioletred: 14381203, papayawhip: 16773077, peachpuff: 16767673, peru: 13468991, pink: 16761035, plum: 14524637, powderblue: 11591910, purple: 8388736, rebeccapurple: 6697881, red: 16711680, rosybrown: 12357519, royalblue: 4286945, saddlebrown: 9127187, salmon: 16416882, sandybrown: 16032864, seagreen: 3050327, seashell: 16774638, sienna: 10506797, silver: 12632256, skyblue: 8900331, slateblue: 6970061, slategray: 7372944, slategrey: 7372944, snow: 16775930, springgreen: 65407, steelblue: 4620980, tan: 13808780, teal: 32896, thistle: 14204888, tomato: 16737095, turquoise: 4251856, violet: 15631086, wheat: 16113331, white: 16777215, whitesmoke: 16119285, yellow: 16776960, yellowgreen: 10145074 };
  var ti = { h: 0, s: 0, l: 0 };
  var aa = { h: 0, s: 0, l: 0 };
  function gc(s10, t, e) {
    return e < 0 && (e += 1), e > 1 && (e -= 1), e < 1 / 6 ? s10 + (t - s10) * 6 * e : e < 1 / 2 ? t : e < 2 / 3 ? s10 + (t - s10) * 6 * (2 / 3 - e) : s10;
  }
  var mt = class {
    constructor(t, e, n) {
      return this.isColor = true, this.r = 1, this.g = 1, this.b = 1, this.set(t, e, n);
    }
    set(t, e, n) {
      if (e === undefined && n === undefined) {
        let i = t;
        i && i.isColor ? this.copy(i) : typeof i == "number" ? this.setHex(i) : typeof i == "string" && this.setStyle(i);
      } else
        this.setRGB(t, e, n);
      return this;
    }
    setScalar(t) {
      return this.r = t, this.g = t, this.b = t, this;
    }
    setHex(t, e = Xe) {
      return t = Math.floor(t), this.r = (t >> 16 & 255) / 255, this.g = (t >> 8 & 255) / 255, this.b = (t & 255) / 255, Qt.colorSpaceToWorking(this, e), this;
    }
    setRGB(t, e, n, i = Qt.workingColorSpace) {
      return this.r = t, this.g = e, this.b = n, Qt.colorSpaceToWorking(this, i), this;
    }
    setHSL(t, e, n, i = Qt.workingColorSpace) {
      if (t = pu(t, 1), e = kt(e, 0, 1), n = kt(n, 0, 1), e === 0)
        this.r = this.g = this.b = n;
      else {
        let r = n <= 0.5 ? n * (1 + e) : n + e - n * e, a = 2 * n - r;
        this.r = gc(a, r, t + 1 / 3), this.g = gc(a, r, t), this.b = gc(a, r, t - 1 / 3);
      }
      return Qt.colorSpaceToWorking(this, i), this;
    }
    setStyle(t, e = Xe) {
      function n(r) {
        r !== undefined && parseFloat(r) < 1 && console.warn("THREE.Color: Alpha component of " + t + " will be ignored.");
      }
      let i;
      if (i = /^(\w+)\(([^\)]*)\)/.exec(t)) {
        let r, a = i[1], o = i[2];
        switch (a) {
          case "rgb":
          case "rgba":
            if (r = /^\s*(\d+)\s*,\s*(\d+)\s*,\s*(\d+)\s*(?:,\s*(\d*\.?\d+)\s*)?$/.exec(o))
              return n(r[4]), this.setRGB(Math.min(255, parseInt(r[1], 10)) / 255, Math.min(255, parseInt(r[2], 10)) / 255, Math.min(255, parseInt(r[3], 10)) / 255, e);
            if (r = /^\s*(\d+)\%\s*,\s*(\d+)\%\s*,\s*(\d+)\%\s*(?:,\s*(\d*\.?\d+)\s*)?$/.exec(o))
              return n(r[4]), this.setRGB(Math.min(100, parseInt(r[1], 10)) / 100, Math.min(100, parseInt(r[2], 10)) / 100, Math.min(100, parseInt(r[3], 10)) / 100, e);
            break;
          case "hsl":
          case "hsla":
            if (r = /^\s*(\d*\.?\d+)\s*,\s*(\d*\.?\d+)\%\s*,\s*(\d*\.?\d+)\%\s*(?:,\s*(\d*\.?\d+)\s*)?$/.exec(o))
              return n(r[4]), this.setHSL(parseFloat(r[1]) / 360, parseFloat(r[2]) / 100, parseFloat(r[3]) / 100, e);
            break;
          default:
            console.warn("THREE.Color: Unknown color model " + t);
        }
      } else if (i = /^\#([A-Fa-f\d]+)$/.exec(t)) {
        let r = i[1], a = r.length;
        if (a === 3)
          return this.setRGB(parseInt(r.charAt(0), 16) / 15, parseInt(r.charAt(1), 16) / 15, parseInt(r.charAt(2), 16) / 15, e);
        if (a === 6)
          return this.setHex(parseInt(r, 16), e);
        console.warn("THREE.Color: Invalid hex color " + t);
      } else if (t && t.length > 0)
        return this.setColorName(t, e);
      return this;
    }
    setColorName(t, e = Xe) {
      let n = qf[t.toLowerCase()];
      return n !== undefined ? this.setHex(n, e) : console.warn("THREE.Color: Unknown color " + t), this;
    }
    clone() {
      return new this.constructor(this.r, this.g, this.b);
    }
    copy(t) {
      return this.r = t.r, this.g = t.g, this.b = t.b, this;
    }
    copySRGBToLinear(t) {
      return this.r = kn(t.r), this.g = kn(t.g), this.b = kn(t.b), this;
    }
    copyLinearToSRGB(t) {
      return this.r = gs(t.r), this.g = gs(t.g), this.b = gs(t.b), this;
    }
    convertSRGBToLinear() {
      return this.copySRGBToLinear(this), this;
    }
    convertLinearToSRGB() {
      return this.copyLinearToSRGB(this), this;
    }
    getHex(t = Xe) {
      return Qt.workingToColorSpace(Le.copy(this), t), Math.round(kt(Le.r * 255, 0, 255)) * 65536 + Math.round(kt(Le.g * 255, 0, 255)) * 256 + Math.round(kt(Le.b * 255, 0, 255));
    }
    getHexString(t = Xe) {
      return ("000000" + this.getHex(t).toString(16)).slice(-6);
    }
    getHSL(t, e = Qt.workingColorSpace) {
      Qt.workingToColorSpace(Le.copy(this), e);
      let { r: n, g: i, b: r } = Le, a = Math.max(n, i, r), o = Math.min(n, i, r), l, c, h = (o + a) / 2;
      if (o === a)
        l = 0, c = 0;
      else {
        let u = a - o;
        switch (c = h <= 0.5 ? u / (a + o) : u / (2 - a - o), a) {
          case n:
            l = (i - r) / u + (i < r ? 6 : 0);
            break;
          case i:
            l = (r - n) / u + 2;
            break;
          case r:
            l = (n - i) / u + 4;
            break;
        }
        l /= 6;
      }
      return t.h = l, t.s = c, t.l = h, t;
    }
    getRGB(t, e = Qt.workingColorSpace) {
      return Qt.workingToColorSpace(Le.copy(this), e), t.r = Le.r, t.g = Le.g, t.b = Le.b, t;
    }
    getStyle(t = Xe) {
      Qt.workingToColorSpace(Le.copy(this), t);
      let { r: e, g: n, b: i } = Le;
      return t !== Xe ? `color(${t} ${e.toFixed(3)} ${n.toFixed(3)} ${i.toFixed(3)})` : `rgb(${Math.round(e * 255)},${Math.round(n * 255)},${Math.round(i * 255)})`;
    }
    offsetHSL(t, e, n) {
      return this.getHSL(ti), this.setHSL(ti.h + t, ti.s + e, ti.l + n);
    }
    add(t) {
      return this.r += t.r, this.g += t.g, this.b += t.b, this;
    }
    addColors(t, e) {
      return this.r = t.r + e.r, this.g = t.g + e.g, this.b = t.b + e.b, this;
    }
    addScalar(t) {
      return this.r += t, this.g += t, this.b += t, this;
    }
    sub(t) {
      return this.r = Math.max(0, this.r - t.r), this.g = Math.max(0, this.g - t.g), this.b = Math.max(0, this.b - t.b), this;
    }
    multiply(t) {
      return this.r *= t.r, this.g *= t.g, this.b *= t.b, this;
    }
    multiplyScalar(t) {
      return this.r *= t, this.g *= t, this.b *= t, this;
    }
    lerp(t, e) {
      return this.r += (t.r - this.r) * e, this.g += (t.g - this.g) * e, this.b += (t.b - this.b) * e, this;
    }
    lerpColors(t, e, n) {
      return this.r = t.r + (e.r - t.r) * n, this.g = t.g + (e.g - t.g) * n, this.b = t.b + (e.b - t.b) * n, this;
    }
    lerpHSL(t, e) {
      this.getHSL(ti), t.getHSL(aa);
      let n = nr(ti.h, aa.h, e), i = nr(ti.s, aa.s, e), r = nr(ti.l, aa.l, e);
      return this.setHSL(n, i, r), this;
    }
    setFromVector3(t) {
      return this.r = t.x, this.g = t.y, this.b = t.z, this;
    }
    applyMatrix3(t) {
      let e = this.r, n = this.g, i = this.b, r = t.elements;
      return this.r = r[0] * e + r[3] * n + r[6] * i, this.g = r[1] * e + r[4] * n + r[7] * i, this.b = r[2] * e + r[5] * n + r[8] * i, this;
    }
    equals(t) {
      return t.r === this.r && t.g === this.g && t.b === this.b;
    }
    fromArray(t, e = 0) {
      return this.r = t[e], this.g = t[e + 1], this.b = t[e + 2], this;
    }
    toArray(t = [], e = 0) {
      return t[e] = this.r, t[e + 1] = this.g, t[e + 2] = this.b, t;
    }
    fromBufferAttribute(t, e) {
      return this.r = t.getX(e), this.g = t.getY(e), this.b = t.getZ(e), this;
    }
    toJSON() {
      return this.getHex();
    }
    *[Symbol.iterator]() {
      yield this.r, yield this.g, yield this.b;
    }
  };
  var Le = new mt;
  mt.NAMES = qf;
  var Qm = 0;
  var Ce = class extends cn {
    constructor() {
      super(), this.isMaterial = true, Object.defineProperty(this, "id", { value: Qm++ }), this.uuid = Qe(), this.name = "", this.type = "Material", this.blending = Ii, this.side = Hn, this.vertexColors = false, this.opacity = 1, this.transparent = false, this.alphaHash = false, this.blendSrc = Ha, this.blendDst = Ga, this.blendEquation = si, this.blendSrcAlpha = null, this.blendDstAlpha = null, this.blendEquationAlpha = null, this.blendColor = new mt(0, 0, 0), this.blendAlpha = 0, this.depthFunc = Pi, this.depthTest = true, this.depthWrite = true, this.stencilWriteMask = 255, this.stencilFunc = Oc, this.stencilRef = 0, this.stencilFuncMask = 255, this.stencilFail = Ti, this.stencilZFail = Ti, this.stencilZPass = Ti, this.stencilWrite = false, this.clippingPlanes = null, this.clipIntersection = false, this.clipShadows = false, this.shadowSide = null, this.colorWrite = true, this.precision = null, this.polygonOffset = false, this.polygonOffsetFactor = 0, this.polygonOffsetUnits = 0, this.dithering = false, this.alphaToCoverage = false, this.premultipliedAlpha = false, this.forceSinglePass = false, this.allowOverride = true, this.visible = true, this.toneMapped = true, this.userData = {}, this.version = 0, this._alphaTest = 0;
    }
    get alphaTest() {
      return this._alphaTest;
    }
    set alphaTest(t) {
      this._alphaTest > 0 != t > 0 && this.version++, this._alphaTest = t;
    }
    onBeforeRender() {}
    onBeforeCompile() {}
    customProgramCacheKey() {
      return this.onBeforeCompile.toString();
    }
    setValues(t) {
      if (t !== undefined)
        for (let e in t) {
          let n = t[e];
          if (n === undefined) {
            console.warn(`THREE.Material: parameter '${e}' has value of undefined.`);
            continue;
          }
          let i = this[e];
          if (i === undefined) {
            console.warn(`THREE.Material: '${e}' is not a property of THREE.${this.type}.`);
            continue;
          }
          i && i.isColor ? i.set(n) : i && i.isVector3 && n && n.isVector3 ? i.copy(n) : this[e] = n;
        }
    }
    toJSON(t) {
      let e = t === undefined || typeof t == "string";
      e && (t = { textures: {}, images: {} });
      let n = { metadata: { version: 4.7, type: "Material", generator: "Material.toJSON" } };
      n.uuid = this.uuid, n.type = this.type, this.name !== "" && (n.name = this.name), this.color && this.color.isColor && (n.color = this.color.getHex()), this.roughness !== undefined && (n.roughness = this.roughness), this.metalness !== undefined && (n.metalness = this.metalness), this.sheen !== undefined && (n.sheen = this.sheen), this.sheenColor && this.sheenColor.isColor && (n.sheenColor = this.sheenColor.getHex()), this.sheenRoughness !== undefined && (n.sheenRoughness = this.sheenRoughness), this.emissive && this.emissive.isColor && (n.emissive = this.emissive.getHex()), this.emissiveIntensity !== undefined && this.emissiveIntensity !== 1 && (n.emissiveIntensity = this.emissiveIntensity), this.specular && this.specular.isColor && (n.specular = this.specular.getHex()), this.specularIntensity !== undefined && (n.specularIntensity = this.specularIntensity), this.specularColor && this.specularColor.isColor && (n.specularColor = this.specularColor.getHex()), this.shininess !== undefined && (n.shininess = this.shininess), this.clearcoat !== undefined && (n.clearcoat = this.clearcoat), this.clearcoatRoughness !== undefined && (n.clearcoatRoughness = this.clearcoatRoughness), this.clearcoatMap && this.clearcoatMap.isTexture && (n.clearcoatMap = this.clearcoatMap.toJSON(t).uuid), this.clearcoatRoughnessMap && this.clearcoatRoughnessMap.isTexture && (n.clearcoatRoughnessMap = this.clearcoatRoughnessMap.toJSON(t).uuid), this.clearcoatNormalMap && this.clearcoatNormalMap.isTexture && (n.clearcoatNormalMap = this.clearcoatNormalMap.toJSON(t).uuid, n.clearcoatNormalScale = this.clearcoatNormalScale.toArray()), this.dispersion !== undefined && (n.dispersion = this.dispersion), this.iridescence !== undefined && (n.iridescence = this.iridescence), this.iridescenceIOR !== undefined && (n.iridescenceIOR = this.iridescenceIOR), this.iridescenceThicknessRange !== undefined && (n.iridescenceThicknessRange = this.iridescenceThicknessRange), this.iridescenceMap && this.iridescenceMap.isTexture && (n.iridescenceMap = this.iridescenceMap.toJSON(t).uuid), this.iridescenceThicknessMap && this.iridescenceThicknessMap.isTexture && (n.iridescenceThicknessMap = this.iridescenceThicknessMap.toJSON(t).uuid), this.anisotropy !== undefined && (n.anisotropy = this.anisotropy), this.anisotropyRotation !== undefined && (n.anisotropyRotation = this.anisotropyRotation), this.anisotropyMap && this.anisotropyMap.isTexture && (n.anisotropyMap = this.anisotropyMap.toJSON(t).uuid), this.map && this.map.isTexture && (n.map = this.map.toJSON(t).uuid), this.matcap && this.matcap.isTexture && (n.matcap = this.matcap.toJSON(t).uuid), this.alphaMap && this.alphaMap.isTexture && (n.alphaMap = this.alphaMap.toJSON(t).uuid), this.lightMap && this.lightMap.isTexture && (n.lightMap = this.lightMap.toJSON(t).uuid, n.lightMapIntensity = this.lightMapIntensity), this.aoMap && this.aoMap.isTexture && (n.aoMap = this.aoMap.toJSON(t).uuid, n.aoMapIntensity = this.aoMapIntensity), this.bumpMap && this.bumpMap.isTexture && (n.bumpMap = this.bumpMap.toJSON(t).uuid, n.bumpScale = this.bumpScale), this.normalMap && this.normalMap.isTexture && (n.normalMap = this.normalMap.toJSON(t).uuid, n.normalMapType = this.normalMapType, n.normalScale = this.normalScale.toArray()), this.displacementMap && this.displacementMap.isTexture && (n.displacementMap = this.displacementMap.toJSON(t).uuid, n.displacementScale = this.displacementScale, n.displacementBias = this.displacementBias), this.roughnessMap && this.roughnessMap.isTexture && (n.roughnessMap = this.roughnessMap.toJSON(t).uuid), this.metalnessMap && this.metalnessMap.isTexture && (n.metalnessMap = this.metalnessMap.toJSON(t).uuid), this.emissiveMap && this.emissiveMap.isTexture && (n.emissiveMap = this.emissiveMap.toJSON(t).uuid), this.specularMap && this.specularMap.isTexture && (n.specularMap = this.specularMap.toJSON(t).uuid), this.specularIntensityMap && this.specularIntensityMap.isTexture && (n.specularIntensityMap = this.specularIntensityMap.toJSON(t).uuid), this.specularColorMap && this.specularColorMap.isTexture && (n.specularColorMap = this.specularColorMap.toJSON(t).uuid), this.envMap && this.envMap.isTexture && (n.envMap = this.envMap.toJSON(t).uuid, this.combine !== undefined && (n.combine = this.combine)), this.envMapRotation !== undefined && (n.envMapRotation = this.envMapRotation.toArray()), this.envMapIntensity !== undefined && (n.envMapIntensity = this.envMapIntensity), this.reflectivity !== undefined && (n.reflectivity = this.reflectivity), this.refractionRatio !== undefined && (n.refractionRatio = this.refractionRatio), this.gradientMap && this.gradientMap.isTexture && (n.gradientMap = this.gradientMap.toJSON(t).uuid), this.transmission !== undefined && (n.transmission = this.transmission), this.transmissionMap && this.transmissionMap.isTexture && (n.transmissionMap = this.transmissionMap.toJSON(t).uuid), this.thickness !== undefined && (n.thickness = this.thickness), this.thicknessMap && this.thicknessMap.isTexture && (n.thicknessMap = this.thicknessMap.toJSON(t).uuid), this.attenuationDistance !== undefined && this.attenuationDistance !== 1 / 0 && (n.attenuationDistance = this.attenuationDistance), this.attenuationColor !== undefined && (n.attenuationColor = this.attenuationColor.getHex()), this.size !== undefined && (n.size = this.size), this.shadowSide !== null && (n.shadowSide = this.shadowSide), this.sizeAttenuation !== undefined && (n.sizeAttenuation = this.sizeAttenuation), this.blending !== Ii && (n.blending = this.blending), this.side !== Hn && (n.side = this.side), this.vertexColors === true && (n.vertexColors = true), this.opacity < 1 && (n.opacity = this.opacity), this.transparent === true && (n.transparent = true), this.blendSrc !== Ha && (n.blendSrc = this.blendSrc), this.blendDst !== Ga && (n.blendDst = this.blendDst), this.blendEquation !== si && (n.blendEquation = this.blendEquation), this.blendSrcAlpha !== null && (n.blendSrcAlpha = this.blendSrcAlpha), this.blendDstAlpha !== null && (n.blendDstAlpha = this.blendDstAlpha), this.blendEquationAlpha !== null && (n.blendEquationAlpha = this.blendEquationAlpha), this.blendColor && this.blendColor.isColor && (n.blendColor = this.blendColor.getHex()), this.blendAlpha !== 0 && (n.blendAlpha = this.blendAlpha), this.depthFunc !== Pi && (n.depthFunc = this.depthFunc), this.depthTest === false && (n.depthTest = this.depthTest), this.depthWrite === false && (n.depthWrite = this.depthWrite), this.colorWrite === false && (n.colorWrite = this.colorWrite), this.stencilWriteMask !== 255 && (n.stencilWriteMask = this.stencilWriteMask), this.stencilFunc !== Oc && (n.stencilFunc = this.stencilFunc), this.stencilRef !== 0 && (n.stencilRef = this.stencilRef), this.stencilFuncMask !== 255 && (n.stencilFuncMask = this.stencilFuncMask), this.stencilFail !== Ti && (n.stencilFail = this.stencilFail), this.stencilZFail !== Ti && (n.stencilZFail = this.stencilZFail), this.stencilZPass !== Ti && (n.stencilZPass = this.stencilZPass), this.stencilWrite === true && (n.stencilWrite = this.stencilWrite), this.rotation !== undefined && this.rotation !== 0 && (n.rotation = this.rotation), this.polygonOffset === true && (n.polygonOffset = true), this.polygonOffsetFactor !== 0 && (n.polygonOffsetFactor = this.polygonOffsetFactor), this.polygonOffsetUnits !== 0 && (n.polygonOffsetUnits = this.polygonOffsetUnits), this.linewidth !== undefined && this.linewidth !== 1 && (n.linewidth = this.linewidth), this.dashSize !== undefined && (n.dashSize = this.dashSize), this.gapSize !== undefined && (n.gapSize = this.gapSize), this.scale !== undefined && (n.scale = this.scale), this.dithering === true && (n.dithering = true), this.alphaTest > 0 && (n.alphaTest = this.alphaTest), this.alphaHash === true && (n.alphaHash = true), this.alphaToCoverage === true && (n.alphaToCoverage = true), this.premultipliedAlpha === true && (n.premultipliedAlpha = true), this.forceSinglePass === true && (n.forceSinglePass = true), this.wireframe === true && (n.wireframe = true), this.wireframeLinewidth > 1 && (n.wireframeLinewidth = this.wireframeLinewidth), this.wireframeLinecap !== "round" && (n.wireframeLinecap = this.wireframeLinecap), this.wireframeLinejoin !== "round" && (n.wireframeLinejoin = this.wireframeLinejoin), this.flatShading === true && (n.flatShading = true), this.visible === false && (n.visible = false), this.toneMapped === false && (n.toneMapped = false), this.fog === false && (n.fog = false), Object.keys(this.userData).length > 0 && (n.userData = this.userData);
      function i(r) {
        let a = [];
        for (let o in r) {
          let l = r[o];
          delete l.metadata, a.push(l);
        }
        return a;
      }
      if (e) {
        let r = i(t.textures), a = i(t.images);
        r.length > 0 && (n.textures = r), a.length > 0 && (n.images = a);
      }
      return n;
    }
    clone() {
      return new this.constructor().copy(this);
    }
    copy(t) {
      this.name = t.name, this.blending = t.blending, this.side = t.side, this.vertexColors = t.vertexColors, this.opacity = t.opacity, this.transparent = t.transparent, this.blendSrc = t.blendSrc, this.blendDst = t.blendDst, this.blendEquation = t.blendEquation, this.blendSrcAlpha = t.blendSrcAlpha, this.blendDstAlpha = t.blendDstAlpha, this.blendEquationAlpha = t.blendEquationAlpha, this.blendColor.copy(t.blendColor), this.blendAlpha = t.blendAlpha, this.depthFunc = t.depthFunc, this.depthTest = t.depthTest, this.depthWrite = t.depthWrite, this.stencilWriteMask = t.stencilWriteMask, this.stencilFunc = t.stencilFunc, this.stencilRef = t.stencilRef, this.stencilFuncMask = t.stencilFuncMask, this.stencilFail = t.stencilFail, this.stencilZFail = t.stencilZFail, this.stencilZPass = t.stencilZPass, this.stencilWrite = t.stencilWrite;
      let e = t.clippingPlanes, n = null;
      if (e !== null) {
        let i = e.length;
        n = new Array(i);
        for (let r = 0;r !== i; ++r)
          n[r] = e[r].clone();
      }
      return this.clippingPlanes = n, this.clipIntersection = t.clipIntersection, this.clipShadows = t.clipShadows, this.shadowSide = t.shadowSide, this.colorWrite = t.colorWrite, this.precision = t.precision, this.polygonOffset = t.polygonOffset, this.polygonOffsetFactor = t.polygonOffsetFactor, this.polygonOffsetUnits = t.polygonOffsetUnits, this.dithering = t.dithering, this.alphaTest = t.alphaTest, this.alphaHash = t.alphaHash, this.alphaToCoverage = t.alphaToCoverage, this.premultipliedAlpha = t.premultipliedAlpha, this.forceSinglePass = t.forceSinglePass, this.visible = t.visible, this.toneMapped = t.toneMapped, this.userData = JSON.parse(JSON.stringify(t.userData)), this;
    }
    dispose() {
      this.dispatchEvent({ type: "dispose" });
    }
    set needsUpdate(t) {
      t === true && this.version++;
    }
  };
  var Tn = class extends Ce {
    constructor(t) {
      super(), this.isMeshBasicMaterial = true, this.type = "MeshBasicMaterial", this.color = new mt(16777215), this.map = null, this.lightMap = null, this.lightMapIntensity = 1, this.aoMap = null, this.aoMapIntensity = 1, this.specularMap = null, this.alphaMap = null, this.envMap = null, this.envMapRotation = new je, this.combine = kr, this.reflectivity = 1, this.refractionRatio = 0.98, this.wireframe = false, this.wireframeLinewidth = 1, this.wireframeLinecap = "round", this.wireframeLinejoin = "round", this.fog = true, this.setValues(t);
    }
    copy(t) {
      return super.copy(t), this.color.copy(t.color), this.map = t.map, this.lightMap = t.lightMap, this.lightMapIntensity = t.lightMapIntensity, this.aoMap = t.aoMap, this.aoMapIntensity = t.aoMapIntensity, this.specularMap = t.specularMap, this.alphaMap = t.alphaMap, this.envMap = t.envMap, this.envMapRotation.copy(t.envMapRotation), this.combine = t.combine, this.reflectivity = t.reflectivity, this.refractionRatio = t.refractionRatio, this.wireframe = t.wireframe, this.wireframeLinewidth = t.wireframeLinewidth, this.wireframeLinecap = t.wireframeLinecap, this.wireframeLinejoin = t.wireframeLinejoin, this.fog = t.fog, this;
    }
  };
  var zn = jm();
  function jm() {
    let s10 = new ArrayBuffer(4), t = new Float32Array(s10), e = new Uint32Array(s10), n = new Uint32Array(512), i = new Uint32Array(512);
    for (let l = 0;l < 256; ++l) {
      let c = l - 127;
      c < -27 ? (n[l] = 0, n[l | 256] = 32768, i[l] = 24, i[l | 256] = 24) : c < -14 ? (n[l] = 1024 >> -c - 14, n[l | 256] = 1024 >> -c - 14 | 32768, i[l] = -c - 1, i[l | 256] = -c - 1) : c <= 15 ? (n[l] = c + 15 << 10, n[l | 256] = c + 15 << 10 | 32768, i[l] = 13, i[l | 256] = 13) : c < 128 ? (n[l] = 31744, n[l | 256] = 64512, i[l] = 24, i[l | 256] = 24) : (n[l] = 31744, n[l | 256] = 64512, i[l] = 13, i[l | 256] = 13);
    }
    let r = new Uint32Array(2048), a = new Uint32Array(64), o = new Uint32Array(64);
    for (let l = 1;l < 1024; ++l) {
      let c = l << 13, h = 0;
      for (;(c & 8388608) === 0; )
        c <<= 1, h -= 8388608;
      c &= -8388609, h += 947912704, r[l] = c | h;
    }
    for (let l = 1024;l < 2048; ++l)
      r[l] = 939524096 + (l - 1024 << 13);
    for (let l = 1;l < 31; ++l)
      a[l] = l << 23;
    a[31] = 1199570944, a[32] = 2147483648;
    for (let l = 33;l < 63; ++l)
      a[l] = 2147483648 + (l - 32 << 23);
    a[63] = 3347054592;
    for (let l = 1;l < 64; ++l)
      l !== 32 && (o[l] = 1024);
    return { floatView: t, uint32View: e, baseTable: n, shiftTable: i, mantissaTable: r, exponentTable: a, offsetTable: o };
  }
  var ve = new w;
  var oa = new $;
  var tg = 0;
  var ie = class {
    constructor(t, e, n = false) {
      if (Array.isArray(t))
        throw new TypeError("THREE.BufferAttribute: array should be a Typed Array.");
      this.isBufferAttribute = true, Object.defineProperty(this, "id", { value: tg++ }), this.name = "", this.array = t, this.itemSize = e, this.count = t !== undefined ? t.length / e : 0, this.normalized = n, this.usage = hr, this.updateRanges = [], this.gpuType = qe, this.version = 0;
    }
    onUploadCallback() {}
    set needsUpdate(t) {
      t === true && this.version++;
    }
    setUsage(t) {
      return this.usage = t, this;
    }
    addUpdateRange(t, e) {
      this.updateRanges.push({ start: t, count: e });
    }
    clearUpdateRanges() {
      this.updateRanges.length = 0;
    }
    copy(t) {
      return this.name = t.name, this.array = new t.array.constructor(t.array), this.itemSize = t.itemSize, this.count = t.count, this.normalized = t.normalized, this.usage = t.usage, this.gpuType = t.gpuType, this;
    }
    copyAt(t, e, n) {
      t *= this.itemSize, n *= e.itemSize;
      for (let i = 0, r = this.itemSize;i < r; i++)
        this.array[t + i] = e.array[n + i];
      return this;
    }
    copyArray(t) {
      return this.array.set(t), this;
    }
    applyMatrix3(t) {
      if (this.itemSize === 2)
        for (let e = 0, n = this.count;e < n; e++)
          oa.fromBufferAttribute(this, e), oa.applyMatrix3(t), this.setXY(e, oa.x, oa.y);
      else if (this.itemSize === 3)
        for (let e = 0, n = this.count;e < n; e++)
          ve.fromBufferAttribute(this, e), ve.applyMatrix3(t), this.setXYZ(e, ve.x, ve.y, ve.z);
      return this;
    }
    applyMatrix4(t) {
      for (let e = 0, n = this.count;e < n; e++)
        ve.fromBufferAttribute(this, e), ve.applyMatrix4(t), this.setXYZ(e, ve.x, ve.y, ve.z);
      return this;
    }
    applyNormalMatrix(t) {
      for (let e = 0, n = this.count;e < n; e++)
        ve.fromBufferAttribute(this, e), ve.applyNormalMatrix(t), this.setXYZ(e, ve.x, ve.y, ve.z);
      return this;
    }
    transformDirection(t) {
      for (let e = 0, n = this.count;e < n; e++)
        ve.fromBufferAttribute(this, e), ve.transformDirection(t), this.setXYZ(e, ve.x, ve.y, ve.z);
      return this;
    }
    set(t, e = 0) {
      return this.array.set(t, e), this;
    }
    getComponent(t, e) {
      let n = this.array[t * this.itemSize + e];
      return this.normalized && (n = ze(n, this.array)), n;
    }
    setComponent(t, e, n) {
      return this.normalized && (n = Xt(n, this.array)), this.array[t * this.itemSize + e] = n, this;
    }
    getX(t) {
      let e = this.array[t * this.itemSize];
      return this.normalized && (e = ze(e, this.array)), e;
    }
    setX(t, e) {
      return this.normalized && (e = Xt(e, this.array)), this.array[t * this.itemSize] = e, this;
    }
    getY(t) {
      let e = this.array[t * this.itemSize + 1];
      return this.normalized && (e = ze(e, this.array)), e;
    }
    setY(t, e) {
      return this.normalized && (e = Xt(e, this.array)), this.array[t * this.itemSize + 1] = e, this;
    }
    getZ(t) {
      let e = this.array[t * this.itemSize + 2];
      return this.normalized && (e = ze(e, this.array)), e;
    }
    setZ(t, e) {
      return this.normalized && (e = Xt(e, this.array)), this.array[t * this.itemSize + 2] = e, this;
    }
    getW(t) {
      let e = this.array[t * this.itemSize + 3];
      return this.normalized && (e = ze(e, this.array)), e;
    }
    setW(t, e) {
      return this.normalized && (e = Xt(e, this.array)), this.array[t * this.itemSize + 3] = e, this;
    }
    setXY(t, e, n) {
      return t *= this.itemSize, this.normalized && (e = Xt(e, this.array), n = Xt(n, this.array)), this.array[t + 0] = e, this.array[t + 1] = n, this;
    }
    setXYZ(t, e, n, i) {
      return t *= this.itemSize, this.normalized && (e = Xt(e, this.array), n = Xt(n, this.array), i = Xt(i, this.array)), this.array[t + 0] = e, this.array[t + 1] = n, this.array[t + 2] = i, this;
    }
    setXYZW(t, e, n, i, r) {
      return t *= this.itemSize, this.normalized && (e = Xt(e, this.array), n = Xt(n, this.array), i = Xt(i, this.array), r = Xt(r, this.array)), this.array[t + 0] = e, this.array[t + 1] = n, this.array[t + 2] = i, this.array[t + 3] = r, this;
    }
    onUpload(t) {
      return this.onUploadCallback = t, this;
    }
    clone() {
      return new this.constructor(this.array, this.itemSize).copy(this);
    }
    toJSON() {
      let t = { itemSize: this.itemSize, type: this.array.constructor.name, array: Array.from(this.array), normalized: this.normalized };
      return this.name !== "" && (t.name = this.name), this.usage !== hr && (t.usage = this.usage), t;
    }
  };
  var fr = class extends ie {
    constructor(t, e, n) {
      super(new Uint16Array(t), e, n);
    }
  };
  var pr = class extends ie {
    constructor(t, e, n) {
      super(new Uint32Array(t), e, n);
    }
  };
  var _t = class extends ie {
    constructor(t, e, n) {
      super(new Float32Array(t), e, n);
    }
  };
  var eg = 0;
  var rn = new Ft;
  var _c = new ne;
  var as = new w;
  var Ke = new we;
  var Xs = new we;
  var Ae = new w;
  var qt = class s10 extends cn {
    constructor() {
      super(), this.isBufferGeometry = true, Object.defineProperty(this, "id", { value: eg++ }), this.uuid = Qe(), this.name = "", this.type = "BufferGeometry", this.index = null, this.indirect = null, this.attributes = {}, this.morphAttributes = {}, this.morphTargetsRelative = false, this.groups = [], this.boundingBox = null, this.boundingSphere = null, this.drawRange = { start: 0, count: 1 / 0 }, this.userData = {};
    }
    getIndex() {
      return this.index;
    }
    setIndex(t) {
      return Array.isArray(t) ? this.index = new ((mu(t)) ? pr : fr)(t, 1) : this.index = t, this;
    }
    setIndirect(t) {
      return this.indirect = t, this;
    }
    getIndirect() {
      return this.indirect;
    }
    getAttribute(t) {
      return this.attributes[t];
    }
    setAttribute(t, e) {
      return this.attributes[t] = e, this;
    }
    deleteAttribute(t) {
      return delete this.attributes[t], this;
    }
    hasAttribute(t) {
      return this.attributes[t] !== undefined;
    }
    addGroup(t, e, n = 0) {
      this.groups.push({ start: t, count: e, materialIndex: n });
    }
    clearGroups() {
      this.groups = [];
    }
    setDrawRange(t, e) {
      this.drawRange.start = t, this.drawRange.count = e;
    }
    applyMatrix4(t) {
      let e = this.attributes.position;
      e !== undefined && (e.applyMatrix4(t), e.needsUpdate = true);
      let n = this.attributes.normal;
      if (n !== undefined) {
        let r = new Gt().getNormalMatrix(t);
        n.applyNormalMatrix(r), n.needsUpdate = true;
      }
      let i = this.attributes.tangent;
      return i !== undefined && (i.transformDirection(t), i.needsUpdate = true), this.boundingBox !== null && this.computeBoundingBox(), this.boundingSphere !== null && this.computeBoundingSphere(), this;
    }
    applyQuaternion(t) {
      return rn.makeRotationFromQuaternion(t), this.applyMatrix4(rn), this;
    }
    rotateX(t) {
      return rn.makeRotationX(t), this.applyMatrix4(rn), this;
    }
    rotateY(t) {
      return rn.makeRotationY(t), this.applyMatrix4(rn), this;
    }
    rotateZ(t) {
      return rn.makeRotationZ(t), this.applyMatrix4(rn), this;
    }
    translate(t, e, n) {
      return rn.makeTranslation(t, e, n), this.applyMatrix4(rn), this;
    }
    scale(t, e, n) {
      return rn.makeScale(t, e, n), this.applyMatrix4(rn), this;
    }
    lookAt(t) {
      return _c.lookAt(t), _c.updateMatrix(), this.applyMatrix4(_c.matrix), this;
    }
    center() {
      return this.computeBoundingBox(), this.boundingBox.getCenter(as).negate(), this.translate(as.x, as.y, as.z), this;
    }
    setFromPoints(t) {
      let e = this.getAttribute("position");
      if (e === undefined) {
        let n = [];
        for (let i = 0, r = t.length;i < r; i++) {
          let a = t[i];
          n.push(a.x, a.y, a.z || 0);
        }
        this.setAttribute("position", new _t(n, 3));
      } else {
        let n = Math.min(t.length, e.count);
        for (let i = 0;i < n; i++) {
          let r = t[i];
          e.setXYZ(i, r.x, r.y, r.z || 0);
        }
        t.length > e.count && console.warn("THREE.BufferGeometry: Buffer size too small for points data. Use .dispose() and create a new geometry."), e.needsUpdate = true;
      }
      return this;
    }
    computeBoundingBox() {
      this.boundingBox === null && (this.boundingBox = new we);
      let t = this.attributes.position, e = this.morphAttributes.position;
      if (t && t.isGLBufferAttribute) {
        console.error("THREE.BufferGeometry.computeBoundingBox(): GLBufferAttribute requires a manual bounding box.", this), this.boundingBox.set(new w(-1 / 0, -1 / 0, -1 / 0), new w(1 / 0, 1 / 0, 1 / 0));
        return;
      }
      if (t !== undefined) {
        if (this.boundingBox.setFromBufferAttribute(t), e)
          for (let n = 0, i = e.length;n < i; n++) {
            let r = e[n];
            Ke.setFromBufferAttribute(r), this.morphTargetsRelative ? (Ae.addVectors(this.boundingBox.min, Ke.min), this.boundingBox.expandByPoint(Ae), Ae.addVectors(this.boundingBox.max, Ke.max), this.boundingBox.expandByPoint(Ae)) : (this.boundingBox.expandByPoint(Ke.min), this.boundingBox.expandByPoint(Ke.max));
          }
      } else
        this.boundingBox.makeEmpty();
      (isNaN(this.boundingBox.min.x) || isNaN(this.boundingBox.min.y) || isNaN(this.boundingBox.min.z)) && console.error('THREE.BufferGeometry.computeBoundingBox(): Computed min/max have NaN values. The "position" attribute is likely to have NaN values.', this);
    }
    computeBoundingSphere() {
      this.boundingSphere === null && (this.boundingSphere = new be);
      let t = this.attributes.position, e = this.morphAttributes.position;
      if (t && t.isGLBufferAttribute) {
        console.error("THREE.BufferGeometry.computeBoundingSphere(): GLBufferAttribute requires a manual bounding sphere.", this), this.boundingSphere.set(new w, 1 / 0);
        return;
      }
      if (t) {
        let n = this.boundingSphere.center;
        if (Ke.setFromBufferAttribute(t), e)
          for (let r = 0, a = e.length;r < a; r++) {
            let o = e[r];
            Xs.setFromBufferAttribute(o), this.morphTargetsRelative ? (Ae.addVectors(Ke.min, Xs.min), Ke.expandByPoint(Ae), Ae.addVectors(Ke.max, Xs.max), Ke.expandByPoint(Ae)) : (Ke.expandByPoint(Xs.min), Ke.expandByPoint(Xs.max));
          }
        Ke.getCenter(n);
        let i = 0;
        for (let r = 0, a = t.count;r < a; r++)
          Ae.fromBufferAttribute(t, r), i = Math.max(i, n.distanceToSquared(Ae));
        if (e)
          for (let r = 0, a = e.length;r < a; r++) {
            let o = e[r], l = this.morphTargetsRelative;
            for (let c = 0, h = o.count;c < h; c++)
              Ae.fromBufferAttribute(o, c), l && (as.fromBufferAttribute(t, c), Ae.add(as)), i = Math.max(i, n.distanceToSquared(Ae));
          }
        this.boundingSphere.radius = Math.sqrt(i), isNaN(this.boundingSphere.radius) && console.error('THREE.BufferGeometry.computeBoundingSphere(): Computed radius is NaN. The "position" attribute is likely to have NaN values.', this);
      }
    }
    computeTangents() {
      let t = this.index, e = this.attributes;
      if (t === null || e.position === undefined || e.normal === undefined || e.uv === undefined) {
        console.error("THREE.BufferGeometry: .computeTangents() failed. Missing required attributes (index, position, normal or uv)");
        return;
      }
      let { position: n, normal: i, uv: r } = e;
      this.hasAttribute("tangent") === false && this.setAttribute("tangent", new ie(new Float32Array(4 * n.count), 4));
      let a = this.getAttribute("tangent"), o = [], l = [];
      for (let P = 0;P < n.count; P++)
        o[P] = new w, l[P] = new w;
      let c = new w, h = new w, u = new w, d = new $, f = new $, m = new $, _ = new w, g = new w;
      function p(P, b, M) {
        c.fromBufferAttribute(n, P), h.fromBufferAttribute(n, b), u.fromBufferAttribute(n, M), d.fromBufferAttribute(r, P), f.fromBufferAttribute(r, b), m.fromBufferAttribute(r, M), h.sub(c), u.sub(c), f.sub(d), m.sub(d);
        let L = 1 / (f.x * m.y - m.x * f.y);
        isFinite(L) && (_.copy(h).multiplyScalar(m.y).addScaledVector(u, -f.y).multiplyScalar(L), g.copy(u).multiplyScalar(f.x).addScaledVector(h, -m.x).multiplyScalar(L), o[P].add(_), o[b].add(_), o[M].add(_), l[P].add(g), l[b].add(g), l[M].add(g));
      }
      let y = this.groups;
      y.length === 0 && (y = [{ start: 0, count: t.count }]);
      for (let P = 0, b = y.length;P < b; ++P) {
        let M = y[P], L = M.start, B = M.count;
        for (let O = L, V = L + B;O < V; O += 3)
          p(t.getX(O + 0), t.getX(O + 1), t.getX(O + 2));
      }
      let v = new w, x = new w, R = new w, T = new w;
      function I(P) {
        R.fromBufferAttribute(i, P), T.copy(R);
        let b = o[P];
        v.copy(b), v.sub(R.multiplyScalar(R.dot(b))).normalize(), x.crossVectors(T, b);
        let L = x.dot(l[P]) < 0 ? -1 : 1;
        a.setXYZW(P, v.x, v.y, v.z, L);
      }
      for (let P = 0, b = y.length;P < b; ++P) {
        let M = y[P], L = M.start, B = M.count;
        for (let O = L, V = L + B;O < V; O += 3)
          I(t.getX(O + 0)), I(t.getX(O + 1)), I(t.getX(O + 2));
      }
    }
    computeVertexNormals() {
      let t = this.index, e = this.getAttribute("position");
      if (e !== undefined) {
        let n = this.getAttribute("normal");
        if (n === undefined)
          n = new ie(new Float32Array(e.count * 3), 3), this.setAttribute("normal", n);
        else
          for (let d = 0, f = n.count;d < f; d++)
            n.setXYZ(d, 0, 0, 0);
        let i = new w, r = new w, a = new w, o = new w, l = new w, c = new w, h = new w, u = new w;
        if (t)
          for (let d = 0, f = t.count;d < f; d += 3) {
            let m = t.getX(d + 0), _ = t.getX(d + 1), g = t.getX(d + 2);
            i.fromBufferAttribute(e, m), r.fromBufferAttribute(e, _), a.fromBufferAttribute(e, g), h.subVectors(a, r), u.subVectors(i, r), h.cross(u), o.fromBufferAttribute(n, m), l.fromBufferAttribute(n, _), c.fromBufferAttribute(n, g), o.add(h), l.add(h), c.add(h), n.setXYZ(m, o.x, o.y, o.z), n.setXYZ(_, l.x, l.y, l.z), n.setXYZ(g, c.x, c.y, c.z);
          }
        else
          for (let d = 0, f = e.count;d < f; d += 3)
            i.fromBufferAttribute(e, d + 0), r.fromBufferAttribute(e, d + 1), a.fromBufferAttribute(e, d + 2), h.subVectors(a, r), u.subVectors(i, r), h.cross(u), n.setXYZ(d + 0, h.x, h.y, h.z), n.setXYZ(d + 1, h.x, h.y, h.z), n.setXYZ(d + 2, h.x, h.y, h.z);
        this.normalizeNormals(), n.needsUpdate = true;
      }
    }
    normalizeNormals() {
      let t = this.attributes.normal;
      for (let e = 0, n = t.count;e < n; e++)
        Ae.fromBufferAttribute(t, e), Ae.normalize(), t.setXYZ(e, Ae.x, Ae.y, Ae.z);
    }
    toNonIndexed() {
      function t(o, l) {
        let { array: c, itemSize: h, normalized: u } = o, d = new c.constructor(l.length * h), f = 0, m = 0;
        for (let _ = 0, g = l.length;_ < g; _++) {
          o.isInterleavedBufferAttribute ? f = l[_] * o.data.stride + o.offset : f = l[_] * h;
          for (let p = 0;p < h; p++)
            d[m++] = c[f++];
        }
        return new ie(d, h, u);
      }
      if (this.index === null)
        return console.warn("THREE.BufferGeometry.toNonIndexed(): BufferGeometry is already non-indexed."), this;
      let e = new s10, n = this.index.array, i = this.attributes;
      for (let o in i) {
        let l = i[o], c = t(l, n);
        e.setAttribute(o, c);
      }
      let r = this.morphAttributes;
      for (let o in r) {
        let l = [], c = r[o];
        for (let h = 0, u = c.length;h < u; h++) {
          let d = c[h], f = t(d, n);
          l.push(f);
        }
        e.morphAttributes[o] = l;
      }
      e.morphTargetsRelative = this.morphTargetsRelative;
      let a = this.groups;
      for (let o = 0, l = a.length;o < l; o++) {
        let c = a[o];
        e.addGroup(c.start, c.count, c.materialIndex);
      }
      return e;
    }
    toJSON() {
      let t = { metadata: { version: 4.7, type: "BufferGeometry", generator: "BufferGeometry.toJSON" } };
      if (t.uuid = this.uuid, t.type = this.type, this.name !== "" && (t.name = this.name), Object.keys(this.userData).length > 0 && (t.userData = this.userData), this.parameters !== undefined) {
        let l = this.parameters;
        for (let c in l)
          l[c] !== undefined && (t[c] = l[c]);
        return t;
      }
      t.data = { attributes: {} };
      let e = this.index;
      e !== null && (t.data.index = { type: e.array.constructor.name, array: Array.prototype.slice.call(e.array) });
      let n = this.attributes;
      for (let l in n) {
        let c = n[l];
        t.data.attributes[l] = c.toJSON(t.data);
      }
      let i = {}, r = false;
      for (let l in this.morphAttributes) {
        let c = this.morphAttributes[l], h = [];
        for (let u = 0, d = c.length;u < d; u++) {
          let f = c[u];
          h.push(f.toJSON(t.data));
        }
        h.length > 0 && (i[l] = h, r = true);
      }
      r && (t.data.morphAttributes = i, t.data.morphTargetsRelative = this.morphTargetsRelative);
      let a = this.groups;
      a.length > 0 && (t.data.groups = JSON.parse(JSON.stringify(a)));
      let o = this.boundingSphere;
      return o !== null && (t.data.boundingSphere = o.toJSON()), t;
    }
    clone() {
      return new this.constructor().copy(this);
    }
    copy(t) {
      this.index = null, this.attributes = {}, this.morphAttributes = {}, this.groups = [], this.boundingBox = null, this.boundingSphere = null;
      let e = {};
      this.name = t.name;
      let n = t.index;
      n !== null && this.setIndex(n.clone());
      let i = t.attributes;
      for (let c in i) {
        let h = i[c];
        this.setAttribute(c, h.clone(e));
      }
      let r = t.morphAttributes;
      for (let c in r) {
        let h = [], u = r[c];
        for (let d = 0, f = u.length;d < f; d++)
          h.push(u[d].clone(e));
        this.morphAttributes[c] = h;
      }
      this.morphTargetsRelative = t.morphTargetsRelative;
      let a = t.groups;
      for (let c = 0, h = a.length;c < h; c++) {
        let u = a[c];
        this.addGroup(u.start, u.count, u.materialIndex);
      }
      let o = t.boundingBox;
      o !== null && (this.boundingBox = o.clone());
      let l = t.boundingSphere;
      return l !== null && (this.boundingSphere = l.clone()), this.drawRange.start = t.drawRange.start, this.drawRange.count = t.drawRange.count, this.userData = t.userData, this;
    }
    dispose() {
      this.dispatchEvent({ type: "dispose" });
    }
  };
  var nd = new Ft;
  var mi = new ri;
  var la = new be;
  var id = new w;
  var ca = new w;
  var ha = new w;
  var ua = new w;
  var xc = new w;
  var da = new w;
  var sd = new w;
  var fa = new w;
  var _e = class extends ne {
    constructor(t = new qt, e = new Tn) {
      super(), this.isMesh = true, this.type = "Mesh", this.geometry = t, this.material = e, this.morphTargetDictionary = undefined, this.morphTargetInfluences = undefined, this.count = 1, this.updateMorphTargets();
    }
    copy(t, e) {
      return super.copy(t, e), t.morphTargetInfluences !== undefined && (this.morphTargetInfluences = t.morphTargetInfluences.slice()), t.morphTargetDictionary !== undefined && (this.morphTargetDictionary = Object.assign({}, t.morphTargetDictionary)), this.material = Array.isArray(t.material) ? t.material.slice() : t.material, this.geometry = t.geometry, this;
    }
    updateMorphTargets() {
      let e = this.geometry.morphAttributes, n = Object.keys(e);
      if (n.length > 0) {
        let i = e[n[0]];
        if (i !== undefined) {
          this.morphTargetInfluences = [], this.morphTargetDictionary = {};
          for (let r = 0, a = i.length;r < a; r++) {
            let o = i[r].name || String(r);
            this.morphTargetInfluences.push(0), this.morphTargetDictionary[o] = r;
          }
        }
      }
    }
    getVertexPosition(t, e) {
      let n = this.geometry, i = n.attributes.position, r = n.morphAttributes.position, a = n.morphTargetsRelative;
      e.fromBufferAttribute(i, t);
      let o = this.morphTargetInfluences;
      if (r && o) {
        da.set(0, 0, 0);
        for (let l = 0, c = r.length;l < c; l++) {
          let h = o[l], u = r[l];
          h !== 0 && (xc.fromBufferAttribute(u, t), a ? da.addScaledVector(xc, h) : da.addScaledVector(xc.sub(e), h));
        }
        e.add(da);
      }
      return e;
    }
    raycast(t, e) {
      let n = this.geometry, i = this.material, r = this.matrixWorld;
      i !== undefined && (n.boundingSphere === null && n.computeBoundingSphere(), la.copy(n.boundingSphere), la.applyMatrix4(r), mi.copy(t.ray).recast(t.near), !(la.containsPoint(mi.origin) === false && (mi.intersectSphere(la, id) === null || mi.origin.distanceToSquared(id) > (t.far - t.near) ** 2)) && (nd.copy(r).invert(), mi.copy(t.ray).applyMatrix4(nd), !(n.boundingBox !== null && mi.intersectsBox(n.boundingBox) === false) && this._computeIntersections(t, e, mi)));
    }
    _computeIntersections(t, e, n) {
      let i, r = this.geometry, a = this.material, o = r.index, l = r.attributes.position, c = r.attributes.uv, h = r.attributes.uv1, u = r.attributes.normal, d = r.groups, f = r.drawRange;
      if (o !== null)
        if (Array.isArray(a))
          for (let m = 0, _ = d.length;m < _; m++) {
            let g = d[m], p = a[g.materialIndex], y = Math.max(g.start, f.start), v = Math.min(o.count, Math.min(g.start + g.count, f.start + f.count));
            for (let x = y, R = v;x < R; x += 3) {
              let T = o.getX(x), I = o.getX(x + 1), P = o.getX(x + 2);
              i = pa(this, p, t, n, c, h, u, T, I, P), i && (i.faceIndex = Math.floor(x / 3), i.face.materialIndex = g.materialIndex, e.push(i));
            }
          }
        else {
          let m = Math.max(0, f.start), _ = Math.min(o.count, f.start + f.count);
          for (let g = m, p = _;g < p; g += 3) {
            let y = o.getX(g), v = o.getX(g + 1), x = o.getX(g + 2);
            i = pa(this, a, t, n, c, h, u, y, v, x), i && (i.faceIndex = Math.floor(g / 3), e.push(i));
          }
        }
      else if (l !== undefined)
        if (Array.isArray(a))
          for (let m = 0, _ = d.length;m < _; m++) {
            let g = d[m], p = a[g.materialIndex], y = Math.max(g.start, f.start), v = Math.min(l.count, Math.min(g.start + g.count, f.start + f.count));
            for (let x = y, R = v;x < R; x += 3) {
              let T = x, I = x + 1, P = x + 2;
              i = pa(this, p, t, n, c, h, u, T, I, P), i && (i.faceIndex = Math.floor(x / 3), i.face.materialIndex = g.materialIndex, e.push(i));
            }
          }
        else {
          let m = Math.max(0, f.start), _ = Math.min(l.count, f.start + f.count);
          for (let g = m, p = _;g < p; g += 3) {
            let y = g, v = g + 1, x = g + 2;
            i = pa(this, a, t, n, c, h, u, y, v, x), i && (i.faceIndex = Math.floor(g / 3), e.push(i));
          }
        }
    }
  };
  function ng(s11, t, e, n, i, r, a, o) {
    let l;
    if (t.side === Ve ? l = n.intersectTriangle(a, r, i, true, o) : l = n.intersectTriangle(i, r, a, t.side === Hn, o), l === null)
      return null;
    fa.copy(o), fa.applyMatrix4(s11.matrixWorld);
    let c = e.ray.origin.distanceTo(fa);
    return c < e.near || c > e.far ? null : { distance: c, point: fa.clone(), object: s11 };
  }
  function pa(s11, t, e, n, i, r, a, o, l, c) {
    s11.getVertexPosition(o, ca), s11.getVertexPosition(l, ha), s11.getVertexPosition(c, ua);
    let h = ng(s11, t, e, n, ca, ha, ua, sd);
    if (h) {
      let u = new w;
      Sn.getBarycoord(sd, ca, ha, ua, u), i && (h.uv = Sn.getInterpolatedAttribute(i, o, l, c, u, new $)), r && (h.uv1 = Sn.getInterpolatedAttribute(r, o, l, c, u, new $)), a && (h.normal = Sn.getInterpolatedAttribute(a, o, l, c, u, new w), h.normal.dot(n.direction) > 0 && h.normal.multiplyScalar(-1));
      let d = { a: o, b: l, c, normal: new w, materialIndex: 0 };
      Sn.getNormal(ca, ha, ua, d.normal), h.face = d, h.barycoord = u;
    }
    return h;
  }
  var Ni = class s11 extends qt {
    constructor(t = 1, e = 1, n = 1, i = 1, r = 1, a = 1) {
      super(), this.type = "BoxGeometry", this.parameters = { width: t, height: e, depth: n, widthSegments: i, heightSegments: r, depthSegments: a };
      let o = this;
      i = Math.floor(i), r = Math.floor(r), a = Math.floor(a);
      let l = [], c = [], h = [], u = [], d = 0, f = 0;
      m("z", "y", "x", -1, -1, n, e, t, a, r, 0), m("z", "y", "x", 1, -1, n, e, -t, a, r, 1), m("x", "z", "y", 1, 1, t, n, e, i, a, 2), m("x", "z", "y", 1, -1, t, n, -e, i, a, 3), m("x", "y", "z", 1, -1, t, e, n, i, r, 4), m("x", "y", "z", -1, -1, t, e, -n, i, r, 5), this.setIndex(l), this.setAttribute("position", new _t(c, 3)), this.setAttribute("normal", new _t(h, 3)), this.setAttribute("uv", new _t(u, 2));
      function m(_, g, p, y, v, x, R, T, I, P, b) {
        let M = x / I, L = R / P, B = x / 2, O = R / 2, V = T / 2, Z = I + 1, H = P + 1, et = 0, G = 0, lt = new w;
        for (let gt = 0;gt < H; gt++) {
          let bt = gt * L - O;
          for (let Wt = 0;Wt < Z; Wt++) {
            let Kt = Wt * M - B;
            lt[_] = Kt * y, lt[g] = bt * v, lt[p] = V, c.push(lt.x, lt.y, lt.z), lt[_] = 0, lt[g] = 0, lt[p] = T > 0 ? 1 : -1, h.push(lt.x, lt.y, lt.z), u.push(Wt / I), u.push(1 - gt / P), et += 1;
          }
        }
        for (let gt = 0;gt < P; gt++)
          for (let bt = 0;bt < I; bt++) {
            let Wt = d + bt + Z * gt, Kt = d + bt + Z * (gt + 1), q = d + (bt + 1) + Z * (gt + 1), rt = d + (bt + 1) + Z * gt;
            l.push(Wt, Kt, rt), l.push(Kt, q, rt), G += 6;
          }
        o.addGroup(f, G, b), f += G, d += et;
      }
    }
    copy(t) {
      return super.copy(t), this.parameters = Object.assign({}, t.parameters), this;
    }
    static fromJSON(t) {
      return new s11(t.width, t.height, t.depth, t.widthSegments, t.heightSegments, t.depthSegments);
    }
  };
  function Xi(s12) {
    let t = {};
    for (let e in s12) {
      t[e] = {};
      for (let n in s12[e]) {
        let i = s12[e][n];
        i && (i.isColor || i.isMatrix3 || i.isMatrix4 || i.isVector2 || i.isVector3 || i.isVector4 || i.isTexture || i.isQuaternion) ? i.isRenderTargetTexture ? (console.warn("UniformsUtils: Textures of render targets cannot be cloned via cloneUniforms() or mergeUniforms()."), t[e][n] = null) : t[e][n] = i.clone() : Array.isArray(i) ? t[e][n] = i.slice() : t[e][n] = i;
      }
    }
    return t;
  }
  function Fe(s12) {
    let t = {};
    for (let e = 0;e < s12.length; e++) {
      let n = Xi(s12[e]);
      for (let i in n)
        t[i] = n[i];
    }
    return t;
  }
  function ig(s12) {
    let t = [];
    for (let e = 0;e < s12.length; e++)
      t.push(s12[e].clone());
    return t;
  }
  function gu(s12) {
    let t = s12.getRenderTarget();
    return t === null ? s12.outputColorSpace : t.isXRRenderTarget === true ? t.texture.colorSpace : Qt.workingColorSpace;
  }
  var Yf = { clone: Xi, merge: Fe };
  var sg = `void main() {
	gl_Position = projectionMatrix * modelViewMatrix * vec4( position, 1.0 );
}`;
  var rg = `void main() {
	gl_FragColor = vec4( 1.0, 0.0, 0.0, 1.0 );
}`;
  var tn = class extends Ce {
    constructor(t) {
      super(), this.isShaderMaterial = true, this.type = "ShaderMaterial", this.defines = {}, this.uniforms = {}, this.uniformsGroups = [], this.vertexShader = sg, this.fragmentShader = rg, this.linewidth = 1, this.wireframe = false, this.wireframeLinewidth = 1, this.fog = false, this.lights = false, this.clipping = false, this.forceSinglePass = true, this.extensions = { clipCullDistance: false, multiDraw: false }, this.defaultAttributeValues = { color: [1, 1, 1], uv: [0, 0], uv1: [0, 0] }, this.index0AttributeName = undefined, this.uniformsNeedUpdate = false, this.glslVersion = null, t !== undefined && this.setValues(t);
    }
    copy(t) {
      return super.copy(t), this.fragmentShader = t.fragmentShader, this.vertexShader = t.vertexShader, this.uniforms = Xi(t.uniforms), this.uniformsGroups = ig(t.uniformsGroups), this.defines = Object.assign({}, t.defines), this.wireframe = t.wireframe, this.wireframeLinewidth = t.wireframeLinewidth, this.fog = t.fog, this.lights = t.lights, this.clipping = t.clipping, this.extensions = Object.assign({}, t.extensions), this.glslVersion = t.glslVersion, this;
    }
    toJSON(t) {
      let e = super.toJSON(t);
      e.glslVersion = this.glslVersion, e.uniforms = {};
      for (let i in this.uniforms) {
        let a = this.uniforms[i].value;
        a && a.isTexture ? e.uniforms[i] = { type: "t", value: a.toJSON(t).uuid } : a && a.isColor ? e.uniforms[i] = { type: "c", value: a.getHex() } : a && a.isVector2 ? e.uniforms[i] = { type: "v2", value: a.toArray() } : a && a.isVector3 ? e.uniforms[i] = { type: "v3", value: a.toArray() } : a && a.isVector4 ? e.uniforms[i] = { type: "v4", value: a.toArray() } : a && a.isMatrix3 ? e.uniforms[i] = { type: "m3", value: a.toArray() } : a && a.isMatrix4 ? e.uniforms[i] = { type: "m4", value: a.toArray() } : e.uniforms[i] = { value: a };
      }
      Object.keys(this.defines).length > 0 && (e.defines = this.defines), e.vertexShader = this.vertexShader, e.fragmentShader = this.fragmentShader, e.lights = this.lights, e.clipping = this.clipping;
      let n = {};
      for (let i in this.extensions)
        this.extensions[i] === true && (n[i] = true);
      return Object.keys(n).length > 0 && (e.extensions = n), e;
    }
  };
  var Ss = class extends ne {
    constructor() {
      super(), this.isCamera = true, this.type = "Camera", this.matrixWorldInverse = new Ft, this.projectionMatrix = new Ft, this.projectionMatrixInverse = new Ft, this.coordinateSystem = on;
    }
    copy(t, e) {
      return super.copy(t, e), this.matrixWorldInverse.copy(t.matrixWorldInverse), this.projectionMatrix.copy(t.projectionMatrix), this.projectionMatrixInverse.copy(t.projectionMatrixInverse), this.coordinateSystem = t.coordinateSystem, this;
    }
    getWorldDirection(t) {
      return super.getWorldDirection(t).negate();
    }
    updateMatrixWorld(t) {
      super.updateMatrixWorld(t), this.matrixWorldInverse.copy(this.matrixWorld).invert();
    }
    updateWorldMatrix(t, e) {
      super.updateWorldMatrix(t, e), this.matrixWorldInverse.copy(this.matrixWorld).invert();
    }
    clone() {
      return new this.constructor().copy(this);
    }
  };
  var ei = new w;
  var rd = new $;
  var ad = new $;
  var Me = class extends Ss {
    constructor(t = 50, e = 1, n = 0.1, i = 2000) {
      super(), this.isPerspectiveCamera = true, this.type = "PerspectiveCamera", this.fov = t, this.zoom = 1, this.near = n, this.far = i, this.focus = 10, this.aspect = e, this.view = null, this.filmGauge = 35, this.filmOffset = 0, this.updateProjectionMatrix();
    }
    copy(t, e) {
      return super.copy(t, e), this.fov = t.fov, this.zoom = t.zoom, this.near = t.near, this.far = t.far, this.focus = t.focus, this.aspect = t.aspect, this.view = t.view === null ? null : Object.assign({}, t.view), this.filmGauge = t.filmGauge, this.filmOffset = t.filmOffset, this;
    }
    setFocalLength(t) {
      let e = 0.5 * this.getFilmHeight() / t;
      this.fov = Di * 2 * Math.atan(e), this.updateProjectionMatrix();
    }
    getFocalLength() {
      let t = Math.tan(Ri * 0.5 * this.fov);
      return 0.5 * this.getFilmHeight() / t;
    }
    getEffectiveFOV() {
      return Di * 2 * Math.atan(Math.tan(Ri * 0.5 * this.fov) / this.zoom);
    }
    getFilmWidth() {
      return this.filmGauge * Math.min(this.aspect, 1);
    }
    getFilmHeight() {
      return this.filmGauge / Math.max(this.aspect, 1);
    }
    getViewBounds(t, e, n) {
      ei.set(-1, -1, 0.5).applyMatrix4(this.projectionMatrixInverse), e.set(ei.x, ei.y).multiplyScalar(-t / ei.z), ei.set(1, 1, 0.5).applyMatrix4(this.projectionMatrixInverse), n.set(ei.x, ei.y).multiplyScalar(-t / ei.z);
    }
    getViewSize(t, e) {
      return this.getViewBounds(t, rd, ad), e.subVectors(ad, rd);
    }
    setViewOffset(t, e, n, i, r, a) {
      this.aspect = t / e, this.view === null && (this.view = { enabled: true, fullWidth: 1, fullHeight: 1, offsetX: 0, offsetY: 0, width: 1, height: 1 }), this.view.enabled = true, this.view.fullWidth = t, this.view.fullHeight = e, this.view.offsetX = n, this.view.offsetY = i, this.view.width = r, this.view.height = a, this.updateProjectionMatrix();
    }
    clearViewOffset() {
      this.view !== null && (this.view.enabled = false), this.updateProjectionMatrix();
    }
    updateProjectionMatrix() {
      let t = this.near, e = t * Math.tan(Ri * 0.5 * this.fov) / this.zoom, n = 2 * e, i = this.aspect * n, r = -0.5 * i, a = this.view;
      if (this.view !== null && this.view.enabled) {
        let { fullWidth: l, fullHeight: c } = a;
        r += a.offsetX * i / l, e -= a.offsetY * n / c, i *= a.width / l, n *= a.height / c;
      }
      let o = this.filmOffset;
      o !== 0 && (r += t * o / this.getFilmWidth()), this.projectionMatrix.makePerspective(r, r + i, e, e - n, t, this.far, this.coordinateSystem), this.projectionMatrixInverse.copy(this.projectionMatrix).invert();
    }
    toJSON(t) {
      let e = super.toJSON(t);
      return e.object.fov = this.fov, e.object.zoom = this.zoom, e.object.near = this.near, e.object.far = this.far, e.object.focus = this.focus, e.object.aspect = this.aspect, this.view !== null && (e.object.view = Object.assign({}, this.view)), e.object.filmGauge = this.filmGauge, e.object.filmOffset = this.filmOffset, e;
    }
  };
  var os = -90;
  var ls = 1;
  var qa = class extends ne {
    constructor(t, e, n) {
      super(), this.type = "CubeCamera", this.renderTarget = n, this.coordinateSystem = null, this.activeMipmapLevel = 0;
      let i = new Me(os, ls, t, e);
      i.layers = this.layers, this.add(i);
      let r = new Me(os, ls, t, e);
      r.layers = this.layers, this.add(r);
      let a = new Me(os, ls, t, e);
      a.layers = this.layers, this.add(a);
      let o = new Me(os, ls, t, e);
      o.layers = this.layers, this.add(o);
      let l = new Me(os, ls, t, e);
      l.layers = this.layers, this.add(l);
      let c = new Me(os, ls, t, e);
      c.layers = this.layers, this.add(c);
    }
    updateCoordinateSystem() {
      let t = this.coordinateSystem, e = this.children.concat(), [n, i, r, a, o, l] = e;
      for (let c of e)
        this.remove(c);
      if (t === on)
        n.up.set(0, 1, 0), n.lookAt(1, 0, 0), i.up.set(0, 1, 0), i.lookAt(-1, 0, 0), r.up.set(0, 0, -1), r.lookAt(0, 1, 0), a.up.set(0, 0, 1), a.lookAt(0, -1, 0), o.up.set(0, 1, 0), o.lookAt(0, 0, 1), l.up.set(0, 1, 0), l.lookAt(0, 0, -1);
      else if (t === ur)
        n.up.set(0, -1, 0), n.lookAt(-1, 0, 0), i.up.set(0, -1, 0), i.lookAt(1, 0, 0), r.up.set(0, 0, 1), r.lookAt(0, 1, 0), a.up.set(0, 0, -1), a.lookAt(0, -1, 0), o.up.set(0, -1, 0), o.lookAt(0, 0, 1), l.up.set(0, -1, 0), l.lookAt(0, 0, -1);
      else
        throw new Error("THREE.CubeCamera.updateCoordinateSystem(): Invalid coordinate system: " + t);
      for (let c of e)
        this.add(c), c.updateMatrixWorld();
    }
    update(t, e) {
      this.parent === null && this.updateMatrixWorld();
      let { renderTarget: n, activeMipmapLevel: i } = this;
      this.coordinateSystem !== t.coordinateSystem && (this.coordinateSystem = t.coordinateSystem, this.updateCoordinateSystem());
      let [r, a, o, l, c, h] = this.children, u = t.getRenderTarget(), d = t.getActiveCubeFace(), f = t.getActiveMipmapLevel(), m = t.xr.enabled;
      t.xr.enabled = false;
      let _ = n.texture.generateMipmaps;
      n.texture.generateMipmaps = false, t.setRenderTarget(n, 0, i), t.render(e, r), t.setRenderTarget(n, 1, i), t.render(e, a), t.setRenderTarget(n, 2, i), t.render(e, o), t.setRenderTarget(n, 3, i), t.render(e, l), t.setRenderTarget(n, 4, i), t.render(e, c), n.texture.generateMipmaps = _, t.setRenderTarget(n, 5, i), t.render(e, h), t.setRenderTarget(u, d, f), t.xr.enabled = m, n.texture.needsPMREMUpdate = true;
    }
  };
  var Fi = class extends ye {
    constructor(t = [], e = Yn, n, i, r, a, o, l, c, h) {
      super(t, e, n, i, r, a, o, l, c, h), this.isCubeTexture = true, this.flipY = false;
    }
    get images() {
      return this.image;
    }
    set images(t) {
      this.image = t;
    }
  };
  var Ya = class extends hn {
    constructor(t = 1, e = {}) {
      super(t, t, e), this.isWebGLCubeRenderTarget = true;
      let n = { width: t, height: t, depth: 1 }, i = [n, n, n, n, n, n];
      this.texture = new Fi(i), this._setTextureOptions(e), this.texture.isRenderTargetTexture = true;
    }
    fromEquirectangularTexture(t, e) {
      this.texture.type = e.type, this.texture.colorSpace = e.colorSpace, this.texture.generateMipmaps = e.generateMipmaps, this.texture.minFilter = e.minFilter, this.texture.magFilter = e.magFilter;
      let n = { uniforms: { tEquirect: { value: null } }, vertexShader: `

				varying vec3 vWorldDirection;

				vec3 transformDirection( in vec3 dir, in mat4 matrix ) {

					return normalize( ( matrix * vec4( dir, 0.0 ) ).xyz );

				}

				void main() {

					vWorldDirection = transformDirection( position, modelMatrix );

					#include <begin_vertex>
					#include <project_vertex>

				}
			`, fragmentShader: `

				uniform sampler2D tEquirect;

				varying vec3 vWorldDirection;

				#include <common>

				void main() {

					vec3 direction = normalize( vWorldDirection );

					vec2 sampleUV = equirectUv( direction );

					gl_FragColor = texture2D( tEquirect, sampleUV );

				}
			` }, i = new Ni(5, 5, 5), r = new tn({ name: "CubemapFromEquirect", uniforms: Xi(n.uniforms), vertexShader: n.vertexShader, fragmentShader: n.fragmentShader, side: Ve, blending: Xn });
      r.uniforms.tEquirect.value = e;
      let a = new _e(i, r), o = e.minFilter;
      return e.minFilter === In && (e.minFilter = Se), new qa(1, 10, this).update(t, a), e.minFilter = o, a.geometry.dispose(), a.material.dispose(), this;
    }
    clear(t, e = true, n = true, i = true) {
      let r = t.getRenderTarget();
      for (let a = 0;a < 6; a++)
        t.setRenderTarget(this, a), t.clear(e, n, i);
      t.setRenderTarget(r);
    }
  };
  var ii = class extends ne {
    constructor() {
      super(), this.isGroup = true, this.type = "Group";
    }
  };
  var ag = { type: "move" };
  var bs = class {
    constructor() {
      this._targetRay = null, this._grip = null, this._hand = null;
    }
    getHandSpace() {
      return this._hand === null && (this._hand = new ii, this._hand.matrixAutoUpdate = false, this._hand.visible = false, this._hand.joints = {}, this._hand.inputState = { pinching: false }), this._hand;
    }
    getTargetRaySpace() {
      return this._targetRay === null && (this._targetRay = new ii, this._targetRay.matrixAutoUpdate = false, this._targetRay.visible = false, this._targetRay.hasLinearVelocity = false, this._targetRay.linearVelocity = new w, this._targetRay.hasAngularVelocity = false, this._targetRay.angularVelocity = new w), this._targetRay;
    }
    getGripSpace() {
      return this._grip === null && (this._grip = new ii, this._grip.matrixAutoUpdate = false, this._grip.visible = false, this._grip.hasLinearVelocity = false, this._grip.linearVelocity = new w, this._grip.hasAngularVelocity = false, this._grip.angularVelocity = new w), this._grip;
    }
    dispatchEvent(t) {
      return this._targetRay !== null && this._targetRay.dispatchEvent(t), this._grip !== null && this._grip.dispatchEvent(t), this._hand !== null && this._hand.dispatchEvent(t), this;
    }
    connect(t) {
      if (t && t.hand) {
        let e = this._hand;
        if (e)
          for (let n of t.hand.values())
            this._getHandJoint(e, n);
      }
      return this.dispatchEvent({ type: "connected", data: t }), this;
    }
    disconnect(t) {
      return this.dispatchEvent({ type: "disconnected", data: t }), this._targetRay !== null && (this._targetRay.visible = false), this._grip !== null && (this._grip.visible = false), this._hand !== null && (this._hand.visible = false), this;
    }
    update(t, e, n) {
      let i = null, r = null, a = null, o = this._targetRay, l = this._grip, c = this._hand;
      if (t && e.session.visibilityState !== "visible-blurred") {
        if (c && t.hand) {
          a = true;
          for (let _ of t.hand.values()) {
            let g = e.getJointPose(_, n), p = this._getHandJoint(c, _);
            g !== null && (p.matrix.fromArray(g.transform.matrix), p.matrix.decompose(p.position, p.rotation, p.scale), p.matrixWorldNeedsUpdate = true, p.jointRadius = g.radius), p.visible = g !== null;
          }
          let h = c.joints["index-finger-tip"], u = c.joints["thumb-tip"], d = h.position.distanceTo(u.position), f = 0.02, m = 0.005;
          c.inputState.pinching && d > f + m ? (c.inputState.pinching = false, this.dispatchEvent({ type: "pinchend", handedness: t.handedness, target: this })) : !c.inputState.pinching && d <= f - m && (c.inputState.pinching = true, this.dispatchEvent({ type: "pinchstart", handedness: t.handedness, target: this }));
        } else
          l !== null && t.gripSpace && (r = e.getPose(t.gripSpace, n), r !== null && (l.matrix.fromArray(r.transform.matrix), l.matrix.decompose(l.position, l.rotation, l.scale), l.matrixWorldNeedsUpdate = true, r.linearVelocity ? (l.hasLinearVelocity = true, l.linearVelocity.copy(r.linearVelocity)) : l.hasLinearVelocity = false, r.angularVelocity ? (l.hasAngularVelocity = true, l.angularVelocity.copy(r.angularVelocity)) : l.hasAngularVelocity = false));
        o !== null && (i = e.getPose(t.targetRaySpace, n), i === null && r !== null && (i = r), i !== null && (o.matrix.fromArray(i.transform.matrix), o.matrix.decompose(o.position, o.rotation, o.scale), o.matrixWorldNeedsUpdate = true, i.linearVelocity ? (o.hasLinearVelocity = true, o.linearVelocity.copy(i.linearVelocity)) : o.hasLinearVelocity = false, i.angularVelocity ? (o.hasAngularVelocity = true, o.angularVelocity.copy(i.angularVelocity)) : o.hasAngularVelocity = false, this.dispatchEvent(ag)));
      }
      return o !== null && (o.visible = i !== null), l !== null && (l.visible = r !== null), c !== null && (c.visible = a !== null), this;
    }
    _getHandJoint(t, e) {
      if (t.joints[e.jointName] === undefined) {
        let n = new ii;
        n.matrixAutoUpdate = false, n.visible = false, t.joints[e.jointName] = n, t.add(n);
      }
      return t.joints[e.jointName];
    }
  };
  var $a = class extends ne {
    constructor() {
      super(), this.isScene = true, this.type = "Scene", this.background = null, this.environment = null, this.fog = null, this.backgroundBlurriness = 0, this.backgroundIntensity = 1, this.backgroundRotation = new je, this.environmentIntensity = 1, this.environmentRotation = new je, this.overrideMaterial = null, typeof __THREE_DEVTOOLS__ < "u" && __THREE_DEVTOOLS__.dispatchEvent(new CustomEvent("observe", { detail: this }));
    }
    copy(t, e) {
      return super.copy(t, e), t.background !== null && (this.background = t.background.clone()), t.environment !== null && (this.environment = t.environment.clone()), t.fog !== null && (this.fog = t.fog.clone()), this.backgroundBlurriness = t.backgroundBlurriness, this.backgroundIntensity = t.backgroundIntensity, this.backgroundRotation.copy(t.backgroundRotation), this.environmentIntensity = t.environmentIntensity, this.environmentRotation.copy(t.environmentRotation), t.overrideMaterial !== null && (this.overrideMaterial = t.overrideMaterial.clone()), this.matrixAutoUpdate = t.matrixAutoUpdate, this;
    }
    toJSON(t) {
      let e = super.toJSON(t);
      return this.fog !== null && (e.object.fog = this.fog.toJSON()), this.backgroundBlurriness > 0 && (e.object.backgroundBlurriness = this.backgroundBlurriness), this.backgroundIntensity !== 1 && (e.object.backgroundIntensity = this.backgroundIntensity), e.object.backgroundRotation = this.backgroundRotation.toArray(), this.environmentIntensity !== 1 && (e.object.environmentIntensity = this.environmentIntensity), e.object.environmentRotation = this.environmentRotation.toArray(), e;
    }
  };
  var Be = new w;
  var qs = new w;
  var hs = new w;
  var us = new w;
  var ds = new $;
  var Ys = new $;
  var Zf = new Ft;
  var ma = new w;
  var Zs = new w;
  var ga = new w;
  var od = new $;
  var vc = new $;
  var ld = new $;
  var xa = new w;
  var cd = new w;
  var hd = new w;
  var ud = new te;
  var dd = new te;
  var og = new w;
  var fd = new Ft;
  var va = new w;
  var yc = new be;
  var pd = new Ft;
  var Mc = new ri;
  var gr = class extends ne {
    constructor() {
      super(), this.isBone = true, this.type = "Bone";
    }
  };
  var ln = class extends ye {
    constructor(t = null, e = 1, n = 1, i, r, a, o, l, c = Re, h = Re, u, d) {
      super(null, a, o, l, c, h, i, r, u, d), this.isDataTexture = true, this.image = { data: t, width: e, height: n }, this.generateMipmaps = false, this.flipY = false, this.unpackAlignment = 1;
    }
  };
  var md = new Ft;
  var lg = new Ft;
  var to = class s12 {
    constructor(t = [], e = []) {
      this.uuid = Qe(), this.bones = t.slice(0), this.boneInverses = e, this.boneMatrices = null, this.boneTexture = null, this.init();
    }
    init() {
      let t = this.bones, e = this.boneInverses;
      if (this.boneMatrices = new Float32Array(t.length * 16), e.length === 0)
        this.calculateInverses();
      else if (t.length !== e.length) {
        console.warn("THREE.Skeleton: Number of inverse bone matrices does not match amount of bones."), this.boneInverses = [];
        for (let n = 0, i = this.bones.length;n < i; n++)
          this.boneInverses.push(new Ft);
      }
    }
    calculateInverses() {
      this.boneInverses.length = 0;
      for (let t = 0, e = this.bones.length;t < e; t++) {
        let n = new Ft;
        this.bones[t] && n.copy(this.bones[t].matrixWorld).invert(), this.boneInverses.push(n);
      }
    }
    pose() {
      for (let t = 0, e = this.bones.length;t < e; t++) {
        let n = this.bones[t];
        n && n.matrixWorld.copy(this.boneInverses[t]).invert();
      }
      for (let t = 0, e = this.bones.length;t < e; t++) {
        let n = this.bones[t];
        n && (n.parent && n.parent.isBone ? (n.matrix.copy(n.parent.matrixWorld).invert(), n.matrix.multiply(n.matrixWorld)) : n.matrix.copy(n.matrixWorld), n.matrix.decompose(n.position, n.quaternion, n.scale));
      }
    }
    update() {
      let t = this.bones, e = this.boneInverses, n = this.boneMatrices, i = this.boneTexture;
      for (let r = 0, a = t.length;r < a; r++) {
        let o = t[r] ? t[r].matrixWorld : lg;
        md.multiplyMatrices(o, e[r]), md.toArray(n, r * 16);
      }
      i !== null && (i.needsUpdate = true);
    }
    clone() {
      return new s12(this.bones, this.boneInverses);
    }
    computeBoneTexture() {
      let t = Math.sqrt(this.bones.length * 4);
      t = Math.ceil(t / 4) * 4, t = Math.max(t, 4);
      let e = new Float32Array(t * t * 4);
      e.set(this.boneMatrices);
      let n = new ln(e, t, t, ke, qe);
      return n.needsUpdate = true, this.boneMatrices = e, this.boneTexture = n, this;
    }
    getBoneByName(t) {
      for (let e = 0, n = this.bones.length;e < n; e++) {
        let i = this.bones[e];
        if (i.name === t)
          return i;
      }
    }
    dispose() {
      this.boneTexture !== null && (this.boneTexture.dispose(), this.boneTexture = null);
    }
    fromJSON(t, e) {
      this.uuid = t.uuid;
      for (let n = 0, i = t.bones.length;n < i; n++) {
        let r = t.bones[n], a = e[r];
        a === undefined && (console.warn("THREE.Skeleton: No bone found with UUID:", r), a = new gr), this.bones.push(a), this.boneInverses.push(new Ft().fromArray(t.boneInverses[n]));
      }
      return this.init(), this;
    }
    toJSON() {
      let t = { metadata: { version: 4.7, type: "Skeleton", generator: "Skeleton.toJSON" }, bones: [], boneInverses: [] };
      t.uuid = this.uuid;
      let e = this.bones, n = this.boneInverses;
      for (let i = 0, r = e.length;i < r; i++) {
        let a = e[i];
        t.bones.push(a.uuid);
        let o = n[i];
        t.boneInverses.push(o.toArray());
      }
      return t;
    }
  };
  var ai = class extends ie {
    constructor(t, e, n, i = 1) {
      super(t, e, n), this.isInstancedBufferAttribute = true, this.meshPerAttribute = i;
    }
    copy(t) {
      return super.copy(t), this.meshPerAttribute = t.meshPerAttribute, this;
    }
    toJSON() {
      let t = super.toJSON();
      return t.meshPerAttribute = this.meshPerAttribute, t.isInstancedBufferAttribute = true, t;
    }
  };
  var fs = new Ft;
  var gd = new Ft;
  var ya = [];
  var _d = new we;
  var cg = new Ft;
  var Js = new _e;
  var $s = new be;
  var eo = class extends _e {
    constructor(t, e, n) {
      super(t, e), this.isInstancedMesh = true, this.instanceMatrix = new ai(new Float32Array(n * 16), 16), this.instanceColor = null, this.morphTexture = null, this.count = n, this.boundingBox = null, this.boundingSphere = null;
      for (let i = 0;i < n; i++)
        this.setMatrixAt(i, cg);
    }
    computeBoundingBox() {
      let t = this.geometry, e = this.count;
      this.boundingBox === null && (this.boundingBox = new we), t.boundingBox === null && t.computeBoundingBox(), this.boundingBox.makeEmpty();
      for (let n = 0;n < e; n++)
        this.getMatrixAt(n, fs), _d.copy(t.boundingBox).applyMatrix4(fs), this.boundingBox.union(_d);
    }
    computeBoundingSphere() {
      let t = this.geometry, e = this.count;
      this.boundingSphere === null && (this.boundingSphere = new be), t.boundingSphere === null && t.computeBoundingSphere(), this.boundingSphere.makeEmpty();
      for (let n = 0;n < e; n++)
        this.getMatrixAt(n, fs), $s.copy(t.boundingSphere).applyMatrix4(fs), this.boundingSphere.union($s);
    }
    copy(t, e) {
      return super.copy(t, e), this.instanceMatrix.copy(t.instanceMatrix), t.morphTexture !== null && (this.morphTexture = t.morphTexture.clone()), t.instanceColor !== null && (this.instanceColor = t.instanceColor.clone()), this.count = t.count, t.boundingBox !== null && (this.boundingBox = t.boundingBox.clone()), t.boundingSphere !== null && (this.boundingSphere = t.boundingSphere.clone()), this;
    }
    getColorAt(t, e) {
      e.fromArray(this.instanceColor.array, t * 3);
    }
    getMatrixAt(t, e) {
      e.fromArray(this.instanceMatrix.array, t * 16);
    }
    getMorphAt(t, e) {
      let n = e.morphTargetInfluences, i = this.morphTexture.source.data.data, r = n.length + 1, a = t * r + 1;
      for (let o = 0;o < n.length; o++)
        n[o] = i[a + o];
    }
    raycast(t, e) {
      let n = this.matrixWorld, i = this.count;
      if (Js.geometry = this.geometry, Js.material = this.material, Js.material !== undefined && (this.boundingSphere === null && this.computeBoundingSphere(), $s.copy(this.boundingSphere), $s.applyMatrix4(n), t.ray.intersectsSphere($s) !== false))
        for (let r = 0;r < i; r++) {
          this.getMatrixAt(r, fs), gd.multiplyMatrices(n, fs), Js.matrixWorld = gd, Js.raycast(t, ya);
          for (let a = 0, o = ya.length;a < o; a++) {
            let l = ya[a];
            l.instanceId = r, l.object = this, e.push(l);
          }
          ya.length = 0;
        }
    }
    setColorAt(t, e) {
      this.instanceColor === null && (this.instanceColor = new ai(new Float32Array(this.instanceMatrix.count * 3).fill(1), 3)), e.toArray(this.instanceColor.array, t * 3);
    }
    setMatrixAt(t, e) {
      e.toArray(this.instanceMatrix.array, t * 16);
    }
    setMorphAt(t, e) {
      let n = e.morphTargetInfluences, i = n.length + 1;
      this.morphTexture === null && (this.morphTexture = new ln(new Float32Array(i * this.count), i, this.count, ml, qe));
      let r = this.morphTexture.source.data.data, a = 0;
      for (let c = 0;c < n.length; c++)
        a += n[c];
      let o = this.geometry.morphTargetsRelative ? 1 : 1 - a, l = i * t;
      r[l] = o, r.set(n, l + 1);
    }
    updateMorphTargets() {}
    dispose() {
      this.dispatchEvent({ type: "dispose" }), this.morphTexture !== null && (this.morphTexture.dispose(), this.morphTexture = null);
    }
  };
  var Sc = new w;
  var hg = new w;
  var ug = new Gt;
  var Mn = class {
    constructor(t = new w(1, 0, 0), e = 0) {
      this.isPlane = true, this.normal = t, this.constant = e;
    }
    set(t, e) {
      return this.normal.copy(t), this.constant = e, this;
    }
    setComponents(t, e, n, i) {
      return this.normal.set(t, e, n), this.constant = i, this;
    }
    setFromNormalAndCoplanarPoint(t, e) {
      return this.normal.copy(t), this.constant = -e.dot(this.normal), this;
    }
    setFromCoplanarPoints(t, e, n) {
      let i = Sc.subVectors(n, e).cross(hg.subVectors(t, e)).normalize();
      return this.setFromNormalAndCoplanarPoint(i, t), this;
    }
    copy(t) {
      return this.normal.copy(t.normal), this.constant = t.constant, this;
    }
    normalize() {
      let t = 1 / this.normal.length();
      return this.normal.multiplyScalar(t), this.constant *= t, this;
    }
    negate() {
      return this.constant *= -1, this.normal.negate(), this;
    }
    distanceToPoint(t) {
      return this.normal.dot(t) + this.constant;
    }
    distanceToSphere(t) {
      return this.distanceToPoint(t.center) - t.radius;
    }
    projectPoint(t, e) {
      return e.copy(t).addScaledVector(this.normal, -this.distanceToPoint(t));
    }
    intersectLine(t, e) {
      let n = t.delta(Sc), i = this.normal.dot(n);
      if (i === 0)
        return this.distanceToPoint(t.start) === 0 ? e.copy(t.start) : null;
      let r = -(t.start.dot(this.normal) + this.constant) / i;
      return r < 0 || r > 1 ? null : e.copy(t.start).addScaledVector(n, r);
    }
    intersectsLine(t) {
      let e = this.distanceToPoint(t.start), n = this.distanceToPoint(t.end);
      return e < 0 && n > 0 || n < 0 && e > 0;
    }
    intersectsBox(t) {
      return t.intersectsPlane(this);
    }
    intersectsSphere(t) {
      return t.intersectsPlane(this);
    }
    coplanarPoint(t) {
      return t.copy(this.normal).multiplyScalar(-this.constant);
    }
    applyMatrix4(t, e) {
      let n = e || ug.getNormalMatrix(t), i = this.coplanarPoint(Sc).applyMatrix4(t), r = this.normal.applyMatrix3(n).normalize();
      return this.constant = -i.dot(r), this;
    }
    translate(t) {
      return this.constant -= t.dot(this.normal), this;
    }
    equals(t) {
      return t.normal.equals(this.normal) && t.constant === this.constant;
    }
    clone() {
      return new this.constructor().copy(this);
    }
  };
  var gi = new be;
  var dg = new $(0.5, 0.5);
  var Ma = new w;
  var oi = class {
    constructor(t = new Mn, e = new Mn, n = new Mn, i = new Mn, r = new Mn, a = new Mn) {
      this.planes = [t, e, n, i, r, a];
    }
    set(t, e, n, i, r, a) {
      let o = this.planes;
      return o[0].copy(t), o[1].copy(e), o[2].copy(n), o[3].copy(i), o[4].copy(r), o[5].copy(a), this;
    }
    copy(t) {
      let e = this.planes;
      for (let n = 0;n < 6; n++)
        e[n].copy(t.planes[n]);
      return this;
    }
    setFromProjectionMatrix(t, e = on) {
      let n = this.planes, i = t.elements, r = i[0], a = i[1], o = i[2], l = i[3], c = i[4], h = i[5], u = i[6], d = i[7], f = i[8], m = i[9], _ = i[10], g = i[11], p = i[12], y = i[13], v = i[14], x = i[15];
      if (n[0].setComponents(l - r, d - c, g - f, x - p).normalize(), n[1].setComponents(l + r, d + c, g + f, x + p).normalize(), n[2].setComponents(l + a, d + h, g + m, x + y).normalize(), n[3].setComponents(l - a, d - h, g - m, x - y).normalize(), n[4].setComponents(l - o, d - u, g - _, x - v).normalize(), e === on)
        n[5].setComponents(l + o, d + u, g + _, x + v).normalize();
      else if (e === ur)
        n[5].setComponents(o, u, _, v).normalize();
      else
        throw new Error("THREE.Frustum.setFromProjectionMatrix(): Invalid coordinate system: " + e);
      return this;
    }
    intersectsObject(t) {
      if (t.boundingSphere !== undefined)
        t.boundingSphere === null && t.computeBoundingSphere(), gi.copy(t.boundingSphere).applyMatrix4(t.matrixWorld);
      else {
        let e = t.geometry;
        e.boundingSphere === null && e.computeBoundingSphere(), gi.copy(e.boundingSphere).applyMatrix4(t.matrixWorld);
      }
      return this.intersectsSphere(gi);
    }
    intersectsSprite(t) {
      gi.center.set(0, 0, 0);
      let e = dg.distanceTo(t.center);
      return gi.radius = 0.7071067811865476 + e, gi.applyMatrix4(t.matrixWorld), this.intersectsSphere(gi);
    }
    intersectsSphere(t) {
      let e = this.planes, n = t.center, i = -t.radius;
      for (let r = 0;r < 6; r++)
        if (e[r].distanceToPoint(n) < i)
          return false;
      return true;
    }
    intersectsBox(t) {
      let e = this.planes;
      for (let n = 0;n < 6; n++) {
        let i = e[n];
        if (Ma.x = i.normal.x > 0 ? t.max.x : t.min.x, Ma.y = i.normal.y > 0 ? t.max.y : t.min.y, Ma.z = i.normal.z > 0 ? t.max.z : t.min.z, i.distanceToPoint(Ma) < 0)
          return false;
      }
      return true;
    }
    containsPoint(t) {
      let e = this.planes;
      for (let n = 0;n < 6; n++)
        if (e[n].distanceToPoint(t) < 0)
          return false;
      return true;
    }
    clone() {
      return new this.constructor().copy(this);
    }
  };
  var vn = new Ft;
  var yn = new oi;
  var no = class s13 {
    constructor() {
      this.coordinateSystem = on;
    }
    intersectsObject(t, e) {
      if (!e.isArrayCamera || e.cameras.length === 0)
        return false;
      for (let n = 0;n < e.cameras.length; n++) {
        let i = e.cameras[n];
        if (vn.multiplyMatrices(i.projectionMatrix, i.matrixWorldInverse), yn.setFromProjectionMatrix(vn, this.coordinateSystem), yn.intersectsObject(t))
          return true;
      }
      return false;
    }
    intersectsSprite(t, e) {
      if (!e || !e.cameras || e.cameras.length === 0)
        return false;
      for (let n = 0;n < e.cameras.length; n++) {
        let i = e.cameras[n];
        if (vn.multiplyMatrices(i.projectionMatrix, i.matrixWorldInverse), yn.setFromProjectionMatrix(vn, this.coordinateSystem), yn.intersectsSprite(t))
          return true;
      }
      return false;
    }
    intersectsSphere(t, e) {
      if (!e || !e.cameras || e.cameras.length === 0)
        return false;
      for (let n = 0;n < e.cameras.length; n++) {
        let i = e.cameras[n];
        if (vn.multiplyMatrices(i.projectionMatrix, i.matrixWorldInverse), yn.setFromProjectionMatrix(vn, this.coordinateSystem), yn.intersectsSphere(t))
          return true;
      }
      return false;
    }
    intersectsBox(t, e) {
      if (!e || !e.cameras || e.cameras.length === 0)
        return false;
      for (let n = 0;n < e.cameras.length; n++) {
        let i = e.cameras[n];
        if (vn.multiplyMatrices(i.projectionMatrix, i.matrixWorldInverse), yn.setFromProjectionMatrix(vn, this.coordinateSystem), yn.intersectsBox(t))
          return true;
      }
      return false;
    }
    containsPoint(t, e) {
      if (!e || !e.cameras || e.cameras.length === 0)
        return false;
      for (let n = 0;n < e.cameras.length; n++) {
        let i = e.cameras[n];
        if (vn.multiplyMatrices(i.projectionMatrix, i.matrixWorldInverse), yn.setFromProjectionMatrix(vn, this.coordinateSystem), yn.containsPoint(t))
          return true;
      }
      return false;
    }
    clone() {
      return new s13;
    }
  };
  var Yc = class {
    constructor() {
      this.index = 0, this.pool = [], this.list = [];
    }
    push(t, e, n, i) {
      let r = this.pool, a = this.list;
      this.index >= r.length && r.push({ start: -1, count: -1, z: -1, index: -1 });
      let o = r[this.index];
      a.push(o), this.index++, o.start = t, o.count = e, o.z = n, o.index = i;
    }
    reset() {
      this.list.length = 0, this.index = 0;
    }
  };
  var Ge = new Ft;
  var mg = new mt(1, 1, 1);
  var xd = new oi;
  var gg = new no;
  var Sa = new we;
  var _i = new be;
  var Ks = new w;
  var vd = new w;
  var _g = new w;
  var Ec = new Yc;
  var De = new _e;
  var so = new w;
  var ro = new w;
  var yd = new Ft;
  var Qs = new ri;
  var Ea = new be;
  var Tc = new w;
  var Md = new w;
  var Sd = new w;
  var bd = new w;
  var Ed = new Ft;
  var Zc = new ri;
  var Aa = new be;
  var wa = new w;
  var jc = class extends ye {
    constructor(t, e, n, i, r, a, o, l, c) {
      super(t, e, n, i, r, a, o, l, c), this.isCanvasTexture = true, this.needsUpdate = true;
    }
  };
  var xr = class extends ye {
    constructor(t, e, n = Zn, i, r, a, o = Re, l = Re, c, h = _s, u = 1) {
      if (h !== _s && h !== Fs)
        throw new Error("DepthTexture format must be either THREE.DepthFormat or THREE.DepthStencilFormat");
      let d = { width: t, height: e, depth: u };
      super(d, i, r, a, o, l, h, n, c), this.isDepthTexture = true, this.flipY = false, this.generateMipmaps = false, this.compareFunction = null;
    }
    copy(t) {
      return super.copy(t), this.source = new bn(Object.assign({}, t.image)), this.compareFunction = t.compareFunction, this;
    }
    toJSON(t) {
      let e = super.toJSON(t);
      return this.compareFunction !== null && (e.compareFunction = this.compareFunction), e;
    }
  };
  var co = class s14 extends qt {
    constructor(t = 1, e = 1, n = 4, i = 8, r = 1) {
      super(), this.type = "CapsuleGeometry", this.parameters = { radius: t, height: e, capSegments: n, radialSegments: i, heightSegments: r }, e = Math.max(0, e), n = Math.max(1, Math.floor(n)), i = Math.max(3, Math.floor(i)), r = Math.max(1, Math.floor(r));
      let a = [], o = [], l = [], c = [], h = e / 2, u = Math.PI / 2 * t, d = e, f = 2 * u + d, m = n * 2 + r, _ = i + 1, g = new w, p = new w;
      for (let y = 0;y <= m; y++) {
        let v = 0, x = 0, R = 0, T = 0;
        if (y <= n) {
          let b = y / n, M = b * Math.PI / 2;
          x = -h - t * Math.cos(M), R = t * Math.sin(M), T = -t * Math.cos(M), v = b * u;
        } else if (y <= n + r) {
          let b = (y - n) / r;
          x = -h + b * e, R = t, T = 0, v = u + b * d;
        } else {
          let b = (y - n - r) / n, M = b * Math.PI / 2;
          x = h + t * Math.sin(M), R = t * Math.cos(M), T = t * Math.sin(M), v = u + d + b * u;
        }
        let I = Math.max(0, Math.min(1, v / f)), P = 0;
        y === 0 ? P = 0.5 / i : y === m && (P = -0.5 / i);
        for (let b = 0;b <= i; b++) {
          let M = b / i, L = M * Math.PI * 2, B = Math.sin(L), O = Math.cos(L);
          p.x = -R * O, p.y = x, p.z = R * B, o.push(p.x, p.y, p.z), g.set(-R * O, T, R * B), g.normalize(), l.push(g.x, g.y, g.z), c.push(M + P, I);
        }
        if (y > 0) {
          let b = (y - 1) * _;
          for (let M = 0;M < i; M++) {
            let L = b + M, B = b + M + 1, O = y * _ + M, V = y * _ + M + 1;
            a.push(L, B, O), a.push(B, V, O);
          }
        }
      }
      this.setIndex(a), this.setAttribute("position", new _t(o, 3)), this.setAttribute("normal", new _t(l, 3)), this.setAttribute("uv", new _t(c, 2));
    }
    copy(t) {
      return super.copy(t), this.parameters = Object.assign({}, t.parameters), this;
    }
    static fromJSON(t) {
      return new s14(t.radius, t.height, t.capSegments, t.radialSegments, t.heightSegments);
    }
  };
  var ho = class s15 extends qt {
    constructor(t = 1, e = 32, n = 0, i = Math.PI * 2) {
      super(), this.type = "CircleGeometry", this.parameters = { radius: t, segments: e, thetaStart: n, thetaLength: i }, e = Math.max(3, e);
      let r = [], a = [], o = [], l = [], c = new w, h = new $;
      a.push(0, 0, 0), o.push(0, 0, 1), l.push(0.5, 0.5);
      for (let u = 0, d = 3;u <= e; u++, d += 3) {
        let f = n + u / e * i;
        c.x = t * Math.cos(f), c.y = t * Math.sin(f), a.push(c.x, c.y, c.z), o.push(0, 0, 1), h.x = (a[d] / t + 1) / 2, h.y = (a[d + 1] / t + 1) / 2, l.push(h.x, h.y);
      }
      for (let u = 1;u <= e; u++)
        r.push(u, u + 1, 0);
      this.setIndex(r), this.setAttribute("position", new _t(a, 3)), this.setAttribute("normal", new _t(o, 3)), this.setAttribute("uv", new _t(l, 2));
    }
    copy(t) {
      return super.copy(t), this.parameters = Object.assign({}, t.parameters), this;
    }
    static fromJSON(t) {
      return new s15(t.radius, t.segments, t.thetaStart, t.thetaLength);
    }
  };
  var vr = class s16 extends qt {
    constructor(t = 1, e = 1, n = 1, i = 32, r = 1, a = false, o = 0, l = Math.PI * 2) {
      super(), this.type = "CylinderGeometry", this.parameters = { radiusTop: t, radiusBottom: e, height: n, radialSegments: i, heightSegments: r, openEnded: a, thetaStart: o, thetaLength: l };
      let c = this;
      i = Math.floor(i), r = Math.floor(r);
      let h = [], u = [], d = [], f = [], m = 0, _ = [], g = n / 2, p = 0;
      y(), a === false && (t > 0 && v(true), e > 0 && v(false)), this.setIndex(h), this.setAttribute("position", new _t(u, 3)), this.setAttribute("normal", new _t(d, 3)), this.setAttribute("uv", new _t(f, 2));
      function y() {
        let x = new w, R = new w, T = 0, I = (e - t) / n;
        for (let P = 0;P <= r; P++) {
          let b = [], M = P / r, L = M * (e - t) + t;
          for (let B = 0;B <= i; B++) {
            let O = B / i, V = O * l + o, Z = Math.sin(V), H = Math.cos(V);
            R.x = L * Z, R.y = -M * n + g, R.z = L * H, u.push(R.x, R.y, R.z), x.set(Z, I, H).normalize(), d.push(x.x, x.y, x.z), f.push(O, 1 - M), b.push(m++);
          }
          _.push(b);
        }
        for (let P = 0;P < i; P++)
          for (let b = 0;b < r; b++) {
            let M = _[b][P], L = _[b + 1][P], B = _[b + 1][P + 1], O = _[b][P + 1];
            (t > 0 || b !== 0) && (h.push(M, L, O), T += 3), (e > 0 || b !== r - 1) && (h.push(L, B, O), T += 3);
          }
        c.addGroup(p, T, 0), p += T;
      }
      function v(x) {
        let R = m, T = new $, I = new w, P = 0, b = x === true ? t : e, M = x === true ? 1 : -1;
        for (let B = 1;B <= i; B++)
          u.push(0, g * M, 0), d.push(0, M, 0), f.push(0.5, 0.5), m++;
        let L = m;
        for (let B = 0;B <= i; B++) {
          let V = B / i * l + o, Z = Math.cos(V), H = Math.sin(V);
          I.x = b * H, I.y = g * M, I.z = b * Z, u.push(I.x, I.y, I.z), d.push(0, M, 0), T.x = Z * 0.5 + 0.5, T.y = H * 0.5 * M + 0.5, f.push(T.x, T.y), m++;
        }
        for (let B = 0;B < i; B++) {
          let O = R + B, V = L + B;
          x === true ? h.push(V, V + 1, O) : h.push(V + 1, V, O), P += 3;
        }
        c.addGroup(p, P, x === true ? 1 : 2), p += P;
      }
    }
    copy(t) {
      return super.copy(t), this.parameters = Object.assign({}, t.parameters), this;
    }
    static fromJSON(t) {
      return new s16(t.radiusTop, t.radiusBottom, t.height, t.radialSegments, t.heightSegments, t.openEnded, t.thetaStart, t.thetaLength);
    }
  };
  var yr = class s17 extends vr {
    constructor(t = 1, e = 1, n = 32, i = 1, r = false, a = 0, o = Math.PI * 2) {
      super(0, t, e, n, i, r, a, o), this.type = "ConeGeometry", this.parameters = { radius: t, height: e, radialSegments: n, heightSegments: i, openEnded: r, thetaStart: a, thetaLength: o };
    }
    static fromJSON(t) {
      return new s17(t.radius, t.height, t.radialSegments, t.heightSegments, t.openEnded, t.thetaStart, t.thetaLength);
    }
  };
  var li = class s18 extends qt {
    constructor(t = [], e = [], n = 1, i = 0) {
      super(), this.type = "PolyhedronGeometry", this.parameters = { vertices: t, indices: e, radius: n, detail: i };
      let r = [], a = [];
      o(i), c(n), h(), this.setAttribute("position", new _t(r, 3)), this.setAttribute("normal", new _t(r.slice(), 3)), this.setAttribute("uv", new _t(a, 2)), i === 0 ? this.computeVertexNormals() : this.normalizeNormals();
      function o(y) {
        let v = new w, x = new w, R = new w;
        for (let T = 0;T < e.length; T += 3)
          f(e[T + 0], v), f(e[T + 1], x), f(e[T + 2], R), l(v, x, R, y);
      }
      function l(y, v, x, R) {
        let T = R + 1, I = [];
        for (let P = 0;P <= T; P++) {
          I[P] = [];
          let b = y.clone().lerp(x, P / T), M = v.clone().lerp(x, P / T), L = T - P;
          for (let B = 0;B <= L; B++)
            B === 0 && P === T ? I[P][B] = b : I[P][B] = b.clone().lerp(M, B / L);
        }
        for (let P = 0;P < T; P++)
          for (let b = 0;b < 2 * (T - P) - 1; b++) {
            let M = Math.floor(b / 2);
            b % 2 === 0 ? (d(I[P][M + 1]), d(I[P + 1][M]), d(I[P][M])) : (d(I[P][M + 1]), d(I[P + 1][M + 1]), d(I[P + 1][M]));
          }
      }
      function c(y) {
        let v = new w;
        for (let x = 0;x < r.length; x += 3)
          v.x = r[x + 0], v.y = r[x + 1], v.z = r[x + 2], v.normalize().multiplyScalar(y), r[x + 0] = v.x, r[x + 1] = v.y, r[x + 2] = v.z;
      }
      function h() {
        let y = new w;
        for (let v = 0;v < r.length; v += 3) {
          y.x = r[v + 0], y.y = r[v + 1], y.z = r[v + 2];
          let x = g(y) / 2 / Math.PI + 0.5, R = p(y) / Math.PI + 0.5;
          a.push(x, 1 - R);
        }
        m(), u();
      }
      function u() {
        for (let y = 0;y < a.length; y += 6) {
          let v = a[y + 0], x = a[y + 2], R = a[y + 4], T = Math.max(v, x, R), I = Math.min(v, x, R);
          T > 0.9 && I < 0.1 && (v < 0.2 && (a[y + 0] += 1), x < 0.2 && (a[y + 2] += 1), R < 0.2 && (a[y + 4] += 1));
        }
      }
      function d(y) {
        r.push(y.x, y.y, y.z);
      }
      function f(y, v) {
        let x = y * 3;
        v.x = t[x + 0], v.y = t[x + 1], v.z = t[x + 2];
      }
      function m() {
        let y = new w, v = new w, x = new w, R = new w, T = new $, I = new $, P = new $;
        for (let b = 0, M = 0;b < r.length; b += 9, M += 6) {
          y.set(r[b + 0], r[b + 1], r[b + 2]), v.set(r[b + 3], r[b + 4], r[b + 5]), x.set(r[b + 6], r[b + 7], r[b + 8]), T.set(a[M + 0], a[M + 1]), I.set(a[M + 2], a[M + 3]), P.set(a[M + 4], a[M + 5]), R.copy(y).add(v).add(x).divideScalar(3);
          let L = g(R);
          _(T, M + 0, y, L), _(I, M + 2, v, L), _(P, M + 4, x, L);
        }
      }
      function _(y, v, x, R) {
        R < 0 && y.x === 1 && (a[v] = y.x - 1), x.x === 0 && x.z === 0 && (a[v] = R / 2 / Math.PI + 0.5);
      }
      function g(y) {
        return Math.atan2(y.z, -y.x);
      }
      function p(y) {
        return Math.atan2(-y.y, Math.sqrt(y.x * y.x + y.z * y.z));
      }
    }
    copy(t) {
      return super.copy(t), this.parameters = Object.assign({}, t.parameters), this;
    }
    static fromJSON(t) {
      return new s18(t.vertices, t.indices, t.radius, t.details);
    }
  };
  var uo = class s19 extends li {
    constructor(t = 1, e = 0) {
      let n = (1 + Math.sqrt(5)) / 2, i = 1 / n, r = [-1, -1, -1, -1, -1, 1, -1, 1, -1, -1, 1, 1, 1, -1, -1, 1, -1, 1, 1, 1, -1, 1, 1, 1, 0, -i, -n, 0, -i, n, 0, i, -n, 0, i, n, -i, -n, 0, -i, n, 0, i, -n, 0, i, n, 0, -n, 0, -i, n, 0, -i, -n, 0, i, n, 0, i], a = [3, 11, 7, 3, 7, 15, 3, 15, 13, 7, 19, 17, 7, 17, 6, 7, 6, 15, 17, 4, 8, 17, 8, 10, 17, 10, 6, 8, 0, 16, 8, 16, 2, 8, 2, 10, 0, 12, 1, 0, 1, 18, 0, 18, 16, 6, 10, 2, 6, 2, 13, 6, 13, 15, 2, 16, 18, 2, 18, 3, 2, 3, 13, 18, 1, 9, 18, 9, 11, 18, 11, 3, 4, 14, 12, 4, 12, 0, 4, 0, 8, 11, 9, 5, 11, 5, 19, 11, 19, 7, 19, 5, 14, 19, 14, 4, 19, 4, 17, 1, 12, 14, 1, 14, 5, 1, 5, 9];
      super(r, a, t, e), this.type = "DodecahedronGeometry", this.parameters = { radius: t, detail: e };
    }
    static fromJSON(t) {
      return new s19(t.radius, t.detail);
    }
  };
  var Ca = new w;
  var Ra = new w;
  var Ac = new w;
  var Ia = new Sn;
  var fo = class extends qt {
    constructor(t = null, e = 1) {
      if (super(), this.type = "EdgesGeometry", this.parameters = { geometry: t, thresholdAngle: e }, t !== null) {
        let i = Math.pow(10, 4), r = Math.cos(Ri * e), a = t.getIndex(), o = t.getAttribute("position"), l = a ? a.count : o.count, c = [0, 0, 0], h = ["a", "b", "c"], u = new Array(3), d = {}, f = [];
        for (let m = 0;m < l; m += 3) {
          a ? (c[0] = a.getX(m), c[1] = a.getX(m + 1), c[2] = a.getX(m + 2)) : (c[0] = m, c[1] = m + 1, c[2] = m + 2);
          let { a: _, b: g, c: p } = Ia;
          if (_.fromBufferAttribute(o, c[0]), g.fromBufferAttribute(o, c[1]), p.fromBufferAttribute(o, c[2]), Ia.getNormal(Ac), u[0] = `${Math.round(_.x * i)},${Math.round(_.y * i)},${Math.round(_.z * i)}`, u[1] = `${Math.round(g.x * i)},${Math.round(g.y * i)},${Math.round(g.z * i)}`, u[2] = `${Math.round(p.x * i)},${Math.round(p.y * i)},${Math.round(p.z * i)}`, !(u[0] === u[1] || u[1] === u[2] || u[2] === u[0]))
            for (let y = 0;y < 3; y++) {
              let v = (y + 1) % 3, x = u[y], R = u[v], T = Ia[h[y]], I = Ia[h[v]], P = `${x}_${R}`, b = `${R}_${x}`;
              b in d && d[b] ? (Ac.dot(d[b].normal) <= r && (f.push(T.x, T.y, T.z), f.push(I.x, I.y, I.z)), d[b] = null) : (P in d) || (d[P] = { index0: c[y], index1: c[v], normal: Ac.clone() });
            }
        }
        for (let m in d)
          if (d[m]) {
            let { index0: _, index1: g } = d[m];
            Ca.fromBufferAttribute(o, _), Ra.fromBufferAttribute(o, g), f.push(Ca.x, Ca.y, Ca.z), f.push(Ra.x, Ra.y, Ra.z);
          }
        this.setAttribute("position", new _t(f, 3));
      }
    }
    copy(t) {
      return super.copy(t), this.parameters = Object.assign({}, t.parameters), this;
    }
  };
  var en = class {
    constructor() {
      this.type = "Curve", this.arcLengthDivisions = 200, this.needsUpdate = false, this.cacheArcLengths = null;
    }
    getPoint() {
      console.warn("THREE.Curve: .getPoint() not implemented.");
    }
    getPointAt(t, e) {
      let n = this.getUtoTmapping(t);
      return this.getPoint(n, e);
    }
    getPoints(t = 5) {
      let e = [];
      for (let n = 0;n <= t; n++)
        e.push(this.getPoint(n / t));
      return e;
    }
    getSpacedPoints(t = 5) {
      let e = [];
      for (let n = 0;n <= t; n++)
        e.push(this.getPointAt(n / t));
      return e;
    }
    getLength() {
      let t = this.getLengths();
      return t[t.length - 1];
    }
    getLengths(t = this.arcLengthDivisions) {
      if (this.cacheArcLengths && this.cacheArcLengths.length === t + 1 && !this.needsUpdate)
        return this.cacheArcLengths;
      this.needsUpdate = false;
      let e = [], n, i = this.getPoint(0), r = 0;
      e.push(0);
      for (let a = 1;a <= t; a++)
        n = this.getPoint(a / t), r += n.distanceTo(i), e.push(r), i = n;
      return this.cacheArcLengths = e, e;
    }
    updateArcLengths() {
      this.needsUpdate = true, this.getLengths();
    }
    getUtoTmapping(t, e = null) {
      let n = this.getLengths(), i = 0, r = n.length, a;
      e ? a = e : a = t * n[r - 1];
      let o = 0, l = r - 1, c;
      for (;o <= l; )
        if (i = Math.floor(o + (l - o) / 2), c = n[i] - a, c < 0)
          o = i + 1;
        else if (c > 0)
          l = i - 1;
        else {
          l = i;
          break;
        }
      if (i = l, n[i] === a)
        return i / (r - 1);
      let h = n[i], d = n[i + 1] - h, f = (a - h) / d;
      return (i + f) / (r - 1);
    }
    getTangent(t, e) {
      let i = t - 0.0001, r = t + 0.0001;
      i < 0 && (i = 0), r > 1 && (r = 1);
      let a = this.getPoint(i), o = this.getPoint(r), l = e || (a.isVector2 ? new $ : new w);
      return l.copy(o).sub(a).normalize(), l;
    }
    getTangentAt(t, e) {
      let n = this.getUtoTmapping(t);
      return this.getTangent(n, e);
    }
    computeFrenetFrames(t, e = false) {
      let n = new w, i = [], r = [], a = [], o = new w, l = new Ft;
      for (let f = 0;f <= t; f++) {
        let m = f / t;
        i[f] = this.getTangentAt(m, new w);
      }
      r[0] = new w, a[0] = new w;
      let c = Number.MAX_VALUE, h = Math.abs(i[0].x), u = Math.abs(i[0].y), d = Math.abs(i[0].z);
      h <= c && (c = h, n.set(1, 0, 0)), u <= c && (c = u, n.set(0, 1, 0)), d <= c && n.set(0, 0, 1), o.crossVectors(i[0], n).normalize(), r[0].crossVectors(i[0], o), a[0].crossVectors(i[0], r[0]);
      for (let f = 1;f <= t; f++) {
        if (r[f] = r[f - 1].clone(), a[f] = a[f - 1].clone(), o.crossVectors(i[f - 1], i[f]), o.length() > Number.EPSILON) {
          o.normalize();
          let m = Math.acos(kt(i[f - 1].dot(i[f]), -1, 1));
          r[f].applyMatrix4(l.makeRotationAxis(o, m));
        }
        a[f].crossVectors(i[f], r[f]);
      }
      if (e === true) {
        let f = Math.acos(kt(r[0].dot(r[t]), -1, 1));
        f /= t, i[0].dot(o.crossVectors(r[0], r[t])) > 0 && (f = -f);
        for (let m = 1;m <= t; m++)
          r[m].applyMatrix4(l.makeRotationAxis(i[m], f * m)), a[m].crossVectors(i[m], r[m]);
      }
      return { tangents: i, normals: r, binormals: a };
    }
    clone() {
      return new this.constructor().copy(this);
    }
    copy(t) {
      return this.arcLengthDivisions = t.arcLengthDivisions, this;
    }
    toJSON() {
      let t = { metadata: { version: 4.7, type: "Curve", generator: "Curve.toJSON" } };
      return t.arcLengthDivisions = this.arcLengthDivisions, t.type = this.type, t;
    }
    fromJSON(t) {
      return this.arcLengthDivisions = t.arcLengthDivisions, this;
    }
  };
  var As = class extends en {
    constructor(t = 0, e = 0, n = 1, i = 1, r = 0, a = Math.PI * 2, o = false, l = 0) {
      super(), this.isEllipseCurve = true, this.type = "EllipseCurve", this.aX = t, this.aY = e, this.xRadius = n, this.yRadius = i, this.aStartAngle = r, this.aEndAngle = a, this.aClockwise = o, this.aRotation = l;
    }
    getPoint(t, e = new $) {
      let n = e, i = Math.PI * 2, r = this.aEndAngle - this.aStartAngle, a = Math.abs(r) < Number.EPSILON;
      for (;r < 0; )
        r += i;
      for (;r > i; )
        r -= i;
      r < Number.EPSILON && (a ? r = 0 : r = i), this.aClockwise === true && !a && (r === i ? r = -i : r = r - i);
      let o = this.aStartAngle + t * r, l = this.aX + this.xRadius * Math.cos(o), c = this.aY + this.yRadius * Math.sin(o);
      if (this.aRotation !== 0) {
        let h = Math.cos(this.aRotation), u = Math.sin(this.aRotation), d = l - this.aX, f = c - this.aY;
        l = d * h - f * u + this.aX, c = d * u + f * h + this.aY;
      }
      return n.set(l, c);
    }
    copy(t) {
      return super.copy(t), this.aX = t.aX, this.aY = t.aY, this.xRadius = t.xRadius, this.yRadius = t.yRadius, this.aStartAngle = t.aStartAngle, this.aEndAngle = t.aEndAngle, this.aClockwise = t.aClockwise, this.aRotation = t.aRotation, this;
    }
    toJSON() {
      let t = super.toJSON();
      return t.aX = this.aX, t.aY = this.aY, t.xRadius = this.xRadius, t.yRadius = this.yRadius, t.aStartAngle = this.aStartAngle, t.aEndAngle = this.aEndAngle, t.aClockwise = this.aClockwise, t.aRotation = this.aRotation, t;
    }
    fromJSON(t) {
      return super.fromJSON(t), this.aX = t.aX, this.aY = t.aY, this.xRadius = t.xRadius, this.yRadius = t.yRadius, this.aStartAngle = t.aStartAngle, this.aEndAngle = t.aEndAngle, this.aClockwise = t.aClockwise, this.aRotation = t.aRotation, this;
    }
  };
  var po = class extends As {
    constructor(t, e, n, i, r, a) {
      super(t, e, n, n, i, r, a), this.isArcCurve = true, this.type = "ArcCurve";
    }
  };
  function _u() {
    let s20 = 0, t = 0, e = 0, n = 0;
    function i(r, a, o, l) {
      s20 = r, t = o, e = -3 * r + 3 * a - 2 * o - l, n = 2 * r - 2 * a + o + l;
    }
    return { initCatmullRom: function(r, a, o, l, c) {
      i(a, o, c * (o - r), c * (l - a));
    }, initNonuniformCatmullRom: function(r, a, o, l, c, h, u) {
      let d = (a - r) / c - (o - r) / (c + h) + (o - a) / h, f = (o - a) / h - (l - a) / (h + u) + (l - o) / u;
      d *= h, f *= h, i(a, o, d, f);
    }, calc: function(r) {
      let a = r * r, o = a * r;
      return s20 + t * r + e * a + n * o;
    } };
  }
  var Pa = new w;
  var wc = new _u;
  var Cc = new _u;
  var Rc = new _u;
  var mo = class extends en {
    constructor(t = [], e = false, n = "centripetal", i = 0.5) {
      super(), this.isCatmullRomCurve3 = true, this.type = "CatmullRomCurve3", this.points = t, this.closed = e, this.curveType = n, this.tension = i;
    }
    getPoint(t, e = new w) {
      let n = e, i = this.points, r = i.length, a = (r - (this.closed ? 0 : 1)) * t, o = Math.floor(a), l = a - o;
      this.closed ? o += o > 0 ? 0 : (Math.floor(Math.abs(o) / r) + 1) * r : l === 0 && o === r - 1 && (o = r - 2, l = 1);
      let c, h;
      this.closed || o > 0 ? c = i[(o - 1) % r] : (Pa.subVectors(i[0], i[1]).add(i[0]), c = Pa);
      let u = i[o % r], d = i[(o + 1) % r];
      if (this.closed || o + 2 < r ? h = i[(o + 2) % r] : (Pa.subVectors(i[r - 1], i[r - 2]).add(i[r - 1]), h = Pa), this.curveType === "centripetal" || this.curveType === "chordal") {
        let f = this.curveType === "chordal" ? 0.5 : 0.25, m = Math.pow(c.distanceToSquared(u), f), _ = Math.pow(u.distanceToSquared(d), f), g = Math.pow(d.distanceToSquared(h), f);
        _ < 0.0001 && (_ = 1), m < 0.0001 && (m = _), g < 0.0001 && (g = _), wc.initNonuniformCatmullRom(c.x, u.x, d.x, h.x, m, _, g), Cc.initNonuniformCatmullRom(c.y, u.y, d.y, h.y, m, _, g), Rc.initNonuniformCatmullRom(c.z, u.z, d.z, h.z, m, _, g);
      } else
        this.curveType === "catmullrom" && (wc.initCatmullRom(c.x, u.x, d.x, h.x, this.tension), Cc.initCatmullRom(c.y, u.y, d.y, h.y, this.tension), Rc.initCatmullRom(c.z, u.z, d.z, h.z, this.tension));
      return n.set(wc.calc(l), Cc.calc(l), Rc.calc(l)), n;
    }
    copy(t) {
      super.copy(t), this.points = [];
      for (let e = 0, n = t.points.length;e < n; e++) {
        let i = t.points[e];
        this.points.push(i.clone());
      }
      return this.closed = t.closed, this.curveType = t.curveType, this.tension = t.tension, this;
    }
    toJSON() {
      let t = super.toJSON();
      t.points = [];
      for (let e = 0, n = this.points.length;e < n; e++) {
        let i = this.points[e];
        t.points.push(i.toArray());
      }
      return t.closed = this.closed, t.curveType = this.curveType, t.tension = this.tension, t;
    }
    fromJSON(t) {
      super.fromJSON(t), this.points = [];
      for (let e = 0, n = t.points.length;e < n; e++) {
        let i = t.points[e];
        this.points.push(new w().fromArray(i));
      }
      return this.closed = t.closed, this.curveType = t.curveType, this.tension = t.tension, this;
    }
  };
  function Ad(s20, t, e, n, i) {
    let r = (n - t) * 0.5, a = (i - e) * 0.5, o = s20 * s20, l = s20 * o;
    return (2 * e - 2 * n + r + a) * l + (-3 * e + 3 * n - 2 * r - a) * o + r * s20 + e;
  }
  function vg(s20, t) {
    let e = 1 - s20;
    return e * e * t;
  }
  function yg(s20, t) {
    return 2 * (1 - s20) * s20 * t;
  }
  function Mg(s20, t) {
    return s20 * s20 * t;
  }
  function ir(s20, t, e, n) {
    return vg(s20, t) + yg(s20, e) + Mg(s20, n);
  }
  function Sg(s20, t) {
    let e = 1 - s20;
    return e * e * e * t;
  }
  function bg(s20, t) {
    let e = 1 - s20;
    return 3 * e * e * s20 * t;
  }
  function Eg(s20, t) {
    return 3 * (1 - s20) * s20 * s20 * t;
  }
  function Tg(s20, t) {
    return s20 * s20 * s20 * t;
  }
  function sr(s20, t, e, n, i) {
    return Sg(s20, t) + bg(s20, e) + Eg(s20, n) + Tg(s20, i);
  }
  var Mr = class extends en {
    constructor(t = new $, e = new $, n = new $, i = new $) {
      super(), this.isCubicBezierCurve = true, this.type = "CubicBezierCurve", this.v0 = t, this.v1 = e, this.v2 = n, this.v3 = i;
    }
    getPoint(t, e = new $) {
      let n = e, i = this.v0, r = this.v1, a = this.v2, o = this.v3;
      return n.set(sr(t, i.x, r.x, a.x, o.x), sr(t, i.y, r.y, a.y, o.y)), n;
    }
    copy(t) {
      return super.copy(t), this.v0.copy(t.v0), this.v1.copy(t.v1), this.v2.copy(t.v2), this.v3.copy(t.v3), this;
    }
    toJSON() {
      let t = super.toJSON();
      return t.v0 = this.v0.toArray(), t.v1 = this.v1.toArray(), t.v2 = this.v2.toArray(), t.v3 = this.v3.toArray(), t;
    }
    fromJSON(t) {
      return super.fromJSON(t), this.v0.fromArray(t.v0), this.v1.fromArray(t.v1), this.v2.fromArray(t.v2), this.v3.fromArray(t.v3), this;
    }
  };
  var go = class extends en {
    constructor(t = new w, e = new w, n = new w, i = new w) {
      super(), this.isCubicBezierCurve3 = true, this.type = "CubicBezierCurve3", this.v0 = t, this.v1 = e, this.v2 = n, this.v3 = i;
    }
    getPoint(t, e = new w) {
      let n = e, i = this.v0, r = this.v1, a = this.v2, o = this.v3;
      return n.set(sr(t, i.x, r.x, a.x, o.x), sr(t, i.y, r.y, a.y, o.y), sr(t, i.z, r.z, a.z, o.z)), n;
    }
    copy(t) {
      return super.copy(t), this.v0.copy(t.v0), this.v1.copy(t.v1), this.v2.copy(t.v2), this.v3.copy(t.v3), this;
    }
    toJSON() {
      let t = super.toJSON();
      return t.v0 = this.v0.toArray(), t.v1 = this.v1.toArray(), t.v2 = this.v2.toArray(), t.v3 = this.v3.toArray(), t;
    }
    fromJSON(t) {
      return super.fromJSON(t), this.v0.fromArray(t.v0), this.v1.fromArray(t.v1), this.v2.fromArray(t.v2), this.v3.fromArray(t.v3), this;
    }
  };
  var Sr = class extends en {
    constructor(t = new $, e = new $) {
      super(), this.isLineCurve = true, this.type = "LineCurve", this.v1 = t, this.v2 = e;
    }
    getPoint(t, e = new $) {
      let n = e;
      return t === 1 ? n.copy(this.v2) : (n.copy(this.v2).sub(this.v1), n.multiplyScalar(t).add(this.v1)), n;
    }
    getPointAt(t, e) {
      return this.getPoint(t, e);
    }
    getTangent(t, e = new $) {
      return e.subVectors(this.v2, this.v1).normalize();
    }
    getTangentAt(t, e) {
      return this.getTangent(t, e);
    }
    copy(t) {
      return super.copy(t), this.v1.copy(t.v1), this.v2.copy(t.v2), this;
    }
    toJSON() {
      let t = super.toJSON();
      return t.v1 = this.v1.toArray(), t.v2 = this.v2.toArray(), t;
    }
    fromJSON(t) {
      return super.fromJSON(t), this.v1.fromArray(t.v1), this.v2.fromArray(t.v2), this;
    }
  };
  var _o = class extends en {
    constructor(t = new w, e = new w) {
      super(), this.isLineCurve3 = true, this.type = "LineCurve3", this.v1 = t, this.v2 = e;
    }
    getPoint(t, e = new w) {
      let n = e;
      return t === 1 ? n.copy(this.v2) : (n.copy(this.v2).sub(this.v1), n.multiplyScalar(t).add(this.v1)), n;
    }
    getPointAt(t, e) {
      return this.getPoint(t, e);
    }
    getTangent(t, e = new w) {
      return e.subVectors(this.v2, this.v1).normalize();
    }
    getTangentAt(t, e) {
      return this.getTangent(t, e);
    }
    copy(t) {
      return super.copy(t), this.v1.copy(t.v1), this.v2.copy(t.v2), this;
    }
    toJSON() {
      let t = super.toJSON();
      return t.v1 = this.v1.toArray(), t.v2 = this.v2.toArray(), t;
    }
    fromJSON(t) {
      return super.fromJSON(t), this.v1.fromArray(t.v1), this.v2.fromArray(t.v2), this;
    }
  };
  var br = class extends en {
    constructor(t = new $, e = new $, n = new $) {
      super(), this.isQuadraticBezierCurve = true, this.type = "QuadraticBezierCurve", this.v0 = t, this.v1 = e, this.v2 = n;
    }
    getPoint(t, e = new $) {
      let n = e, i = this.v0, r = this.v1, a = this.v2;
      return n.set(ir(t, i.x, r.x, a.x), ir(t, i.y, r.y, a.y)), n;
    }
    copy(t) {
      return super.copy(t), this.v0.copy(t.v0), this.v1.copy(t.v1), this.v2.copy(t.v2), this;
    }
    toJSON() {
      let t = super.toJSON();
      return t.v0 = this.v0.toArray(), t.v1 = this.v1.toArray(), t.v2 = this.v2.toArray(), t;
    }
    fromJSON(t) {
      return super.fromJSON(t), this.v0.fromArray(t.v0), this.v1.fromArray(t.v1), this.v2.fromArray(t.v2), this;
    }
  };
  var Er = class extends en {
    constructor(t = new w, e = new w, n = new w) {
      super(), this.isQuadraticBezierCurve3 = true, this.type = "QuadraticBezierCurve3", this.v0 = t, this.v1 = e, this.v2 = n;
    }
    getPoint(t, e = new w) {
      let n = e, i = this.v0, r = this.v1, a = this.v2;
      return n.set(ir(t, i.x, r.x, a.x), ir(t, i.y, r.y, a.y), ir(t, i.z, r.z, a.z)), n;
    }
    copy(t) {
      return super.copy(t), this.v0.copy(t.v0), this.v1.copy(t.v1), this.v2.copy(t.v2), this;
    }
    toJSON() {
      let t = super.toJSON();
      return t.v0 = this.v0.toArray(), t.v1 = this.v1.toArray(), t.v2 = this.v2.toArray(), t;
    }
    fromJSON(t) {
      return super.fromJSON(t), this.v0.fromArray(t.v0), this.v1.fromArray(t.v1), this.v2.fromArray(t.v2), this;
    }
  };
  var Tr = class extends en {
    constructor(t = []) {
      super(), this.isSplineCurve = true, this.type = "SplineCurve", this.points = t;
    }
    getPoint(t, e = new $) {
      let n = e, i = this.points, r = (i.length - 1) * t, a = Math.floor(r), o = r - a, l = i[a === 0 ? a : a - 1], c = i[a], h = i[a > i.length - 2 ? i.length - 1 : a + 1], u = i[a > i.length - 3 ? i.length - 1 : a + 2];
      return n.set(Ad(o, l.x, c.x, h.x, u.x), Ad(o, l.y, c.y, h.y, u.y)), n;
    }
    copy(t) {
      super.copy(t), this.points = [];
      for (let e = 0, n = t.points.length;e < n; e++) {
        let i = t.points[e];
        this.points.push(i.clone());
      }
      return this;
    }
    toJSON() {
      let t = super.toJSON();
      t.points = [];
      for (let e = 0, n = this.points.length;e < n; e++) {
        let i = this.points[e];
        t.points.push(i.toArray());
      }
      return t;
    }
    fromJSON(t) {
      super.fromJSON(t), this.points = [];
      for (let e = 0, n = t.points.length;e < n; e++) {
        let i = t.points[e];
        this.points.push(new $().fromArray(i));
      }
      return this;
    }
  };
  var xo = Object.freeze({ __proto__: null, ArcCurve: po, CatmullRomCurve3: mo, CubicBezierCurve: Mr, CubicBezierCurve3: go, EllipseCurve: As, LineCurve: Sr, LineCurve3: _o, QuadraticBezierCurve: br, QuadraticBezierCurve3: Er, SplineCurve: Tr });
  var vo = class extends en {
    constructor() {
      super(), this.type = "CurvePath", this.curves = [], this.autoClose = false;
    }
    add(t) {
      this.curves.push(t);
    }
    closePath() {
      let t = this.curves[0].getPoint(0), e = this.curves[this.curves.length - 1].getPoint(1);
      if (!t.equals(e)) {
        let n = t.isVector2 === true ? "LineCurve" : "LineCurve3";
        this.curves.push(new xo[n](e, t));
      }
      return this;
    }
    getPoint(t, e) {
      let n = t * this.getLength(), i = this.getCurveLengths(), r = 0;
      for (;r < i.length; ) {
        if (i[r] >= n) {
          let a = i[r] - n, o = this.curves[r], l = o.getLength(), c = l === 0 ? 0 : 1 - a / l;
          return o.getPointAt(c, e);
        }
        r++;
      }
      return null;
    }
    getLength() {
      let t = this.getCurveLengths();
      return t[t.length - 1];
    }
    updateArcLengths() {
      this.needsUpdate = true, this.cacheLengths = null, this.getCurveLengths();
    }
    getCurveLengths() {
      if (this.cacheLengths && this.cacheLengths.length === this.curves.length)
        return this.cacheLengths;
      let t = [], e = 0;
      for (let n = 0, i = this.curves.length;n < i; n++)
        e += this.curves[n].getLength(), t.push(e);
      return this.cacheLengths = t, t;
    }
    getSpacedPoints(t = 40) {
      let e = [];
      for (let n = 0;n <= t; n++)
        e.push(this.getPoint(n / t));
      return this.autoClose && e.push(e[0]), e;
    }
    getPoints(t = 12) {
      let e = [], n;
      for (let i = 0, r = this.curves;i < r.length; i++) {
        let a = r[i], o = a.isEllipseCurve ? t * 2 : a.isLineCurve || a.isLineCurve3 ? 1 : a.isSplineCurve ? t * a.points.length : t, l = a.getPoints(o);
        for (let c = 0;c < l.length; c++) {
          let h = l[c];
          n && n.equals(h) || (e.push(h), n = h);
        }
      }
      return this.autoClose && e.length > 1 && !e[e.length - 1].equals(e[0]) && e.push(e[0]), e;
    }
    copy(t) {
      super.copy(t), this.curves = [];
      for (let e = 0, n = t.curves.length;e < n; e++) {
        let i = t.curves[e];
        this.curves.push(i.clone());
      }
      return this.autoClose = t.autoClose, this;
    }
    toJSON() {
      let t = super.toJSON();
      t.autoClose = this.autoClose, t.curves = [];
      for (let e = 0, n = this.curves.length;e < n; e++) {
        let i = this.curves[e];
        t.curves.push(i.toJSON());
      }
      return t;
    }
    fromJSON(t) {
      super.fromJSON(t), this.autoClose = t.autoClose, this.curves = [];
      for (let e = 0, n = t.curves.length;e < n; e++) {
        let i = t.curves[e];
        this.curves.push(new xo[i.type]().fromJSON(i));
      }
      return this;
    }
  };
  var ws = class extends vo {
    constructor(t) {
      super(), this.type = "Path", this.currentPoint = new $, t && this.setFromPoints(t);
    }
    setFromPoints(t) {
      this.moveTo(t[0].x, t[0].y);
      for (let e = 1, n = t.length;e < n; e++)
        this.lineTo(t[e].x, t[e].y);
      return this;
    }
    moveTo(t, e) {
      return this.currentPoint.set(t, e), this;
    }
    lineTo(t, e) {
      let n = new Sr(this.currentPoint.clone(), new $(t, e));
      return this.curves.push(n), this.currentPoint.set(t, e), this;
    }
    quadraticCurveTo(t, e, n, i) {
      let r = new br(this.currentPoint.clone(), new $(t, e), new $(n, i));
      return this.curves.push(r), this.currentPoint.set(n, i), this;
    }
    bezierCurveTo(t, e, n, i, r, a) {
      let o = new Mr(this.currentPoint.clone(), new $(t, e), new $(n, i), new $(r, a));
      return this.curves.push(o), this.currentPoint.set(r, a), this;
    }
    splineThru(t) {
      let e = [this.currentPoint.clone()].concat(t), n = new Tr(e);
      return this.curves.push(n), this.currentPoint.copy(t[t.length - 1]), this;
    }
    arc(t, e, n, i, r, a) {
      let o = this.currentPoint.x, l = this.currentPoint.y;
      return this.absarc(t + o, e + l, n, i, r, a), this;
    }
    absarc(t, e, n, i, r, a) {
      return this.absellipse(t, e, n, n, i, r, a), this;
    }
    ellipse(t, e, n, i, r, a, o, l) {
      let c = this.currentPoint.x, h = this.currentPoint.y;
      return this.absellipse(t + c, e + h, n, i, r, a, o, l), this;
    }
    absellipse(t, e, n, i, r, a, o, l) {
      let c = new As(t, e, n, i, r, a, o, l);
      if (this.curves.length > 0) {
        let u = c.getPoint(0);
        u.equals(this.currentPoint) || this.lineTo(u.x, u.y);
      }
      this.curves.push(c);
      let h = c.getPoint(1);
      return this.currentPoint.copy(h), this;
    }
    copy(t) {
      return super.copy(t), this.currentPoint.copy(t.currentPoint), this;
    }
    toJSON() {
      let t = super.toJSON();
      return t.currentPoint = this.currentPoint.toArray(), t;
    }
    fromJSON(t) {
      return super.fromJSON(t), this.currentPoint.fromArray(t.currentPoint), this;
    }
  };
  var Vn = class extends ws {
    constructor(t) {
      super(t), this.uuid = Qe(), this.type = "Shape", this.holes = [];
    }
    getPointsHoles(t) {
      let e = [];
      for (let n = 0, i = this.holes.length;n < i; n++)
        e[n] = this.holes[n].getPoints(t);
      return e;
    }
    extractPoints(t) {
      return { shape: this.getPoints(t), holes: this.getPointsHoles(t) };
    }
    copy(t) {
      super.copy(t), this.holes = [];
      for (let e = 0, n = t.holes.length;e < n; e++) {
        let i = t.holes[e];
        this.holes.push(i.clone());
      }
      return this;
    }
    toJSON() {
      let t = super.toJSON();
      t.uuid = this.uuid, t.holes = [];
      for (let e = 0, n = this.holes.length;e < n; e++) {
        let i = this.holes[e];
        t.holes.push(i.toJSON());
      }
      return t;
    }
    fromJSON(t) {
      super.fromJSON(t), this.uuid = t.uuid, this.holes = [];
      for (let e = 0, n = t.holes.length;e < n; e++) {
        let i = t.holes[e];
        this.holes.push(new ws().fromJSON(i));
      }
      return this;
    }
  };
  function Ag(s20, t, e = 2) {
    let n = t && t.length, i = n ? t[0] * e : s20.length, r = Jf(s20, 0, i, e, true), a = [];
    if (!r || r.next === r.prev)
      return a;
    let o, l, c;
    if (n && (r = Pg(s20, t, r, e)), s20.length > 80 * e) {
      o = 1 / 0, l = 1 / 0;
      let h = -1 / 0, u = -1 / 0;
      for (let d = e;d < i; d += e) {
        let f = s20[d], m = s20[d + 1];
        f < o && (o = f), m < l && (l = m), f > h && (h = f), m > u && (u = m);
      }
      c = Math.max(h - o, u - l), c = c !== 0 ? 32767 / c : 0;
    }
    return Ar(r, a, e, o, l, c, 0), a;
  }
  function Jf(s20, t, e, n, i) {
    let r;
    if (i === Hg(s20, t, e, n) > 0)
      for (let a = t;a < e; a += n)
        r = wd(a / n | 0, s20[a], s20[a + 1], r);
    else
      for (let a = e - n;a >= t; a -= n)
        r = wd(a / n | 0, s20[a], s20[a + 1], r);
    return r && Cs(r, r.next) && (Cr(r), r = r.next), r;
  }
  function Bi(s20, t) {
    if (!s20)
      return s20;
    t || (t = s20);
    let e = s20, n;
    do
      if (n = false, !e.steiner && (Cs(e, e.next) || pe(e.prev, e, e.next) === 0)) {
        if (Cr(e), e = t = e.prev, e === e.next)
          break;
        n = true;
      } else
        e = e.next;
    while (n || e !== t);
    return t;
  }
  function Ar(s20, t, e, n, i, r, a) {
    if (!s20)
      return;
    !a && r && Fg(s20, n, i, r);
    let o = s20;
    for (;s20.prev !== s20.next; ) {
      let { prev: l, next: c } = s20;
      if (r ? Cg(s20, n, i, r) : wg(s20)) {
        t.push(l.i, s20.i, c.i), Cr(s20), s20 = c.next, o = c.next;
        continue;
      }
      if (s20 = c, s20 === o) {
        a ? a === 1 ? (s20 = Rg(Bi(s20), t), Ar(s20, t, e, n, i, r, 2)) : a === 2 && Ig(s20, t, e, n, i, r) : Ar(Bi(s20), t, e, n, i, r, 1);
        break;
      }
    }
  }
  function wg(s20) {
    let t = s20.prev, e = s20, n = s20.next;
    if (pe(t, e, n) >= 0)
      return false;
    let i = t.x, r = e.x, a = n.x, o = t.y, l = e.y, c = n.y, h = Math.min(i, r, a), u = Math.min(o, l, c), d = Math.max(i, r, a), f = Math.max(o, l, c), m = n.next;
    for (;m !== t; ) {
      if (m.x >= h && m.x <= d && m.y >= u && m.y <= f && er(i, o, r, l, a, c, m.x, m.y) && pe(m.prev, m, m.next) >= 0)
        return false;
      m = m.next;
    }
    return true;
  }
  function Cg(s20, t, e, n) {
    let i = s20.prev, r = s20, a = s20.next;
    if (pe(i, r, a) >= 0)
      return false;
    let o = i.x, l = r.x, c = a.x, h = i.y, u = r.y, d = a.y, f = Math.min(o, l, c), m = Math.min(h, u, d), _ = Math.max(o, l, c), g = Math.max(h, u, d), p = th(f, m, t, e, n), y = th(_, g, t, e, n), v = s20.prevZ, x = s20.nextZ;
    for (;v && v.z >= p && x && x.z <= y; ) {
      if (v.x >= f && v.x <= _ && v.y >= m && v.y <= g && v !== i && v !== a && er(o, h, l, u, c, d, v.x, v.y) && pe(v.prev, v, v.next) >= 0 || (v = v.prevZ, x.x >= f && x.x <= _ && x.y >= m && x.y <= g && x !== i && x !== a && er(o, h, l, u, c, d, x.x, x.y) && pe(x.prev, x, x.next) >= 0))
        return false;
      x = x.nextZ;
    }
    for (;v && v.z >= p; ) {
      if (v.x >= f && v.x <= _ && v.y >= m && v.y <= g && v !== i && v !== a && er(o, h, l, u, c, d, v.x, v.y) && pe(v.prev, v, v.next) >= 0)
        return false;
      v = v.prevZ;
    }
    for (;x && x.z <= y; ) {
      if (x.x >= f && x.x <= _ && x.y >= m && x.y <= g && x !== i && x !== a && er(o, h, l, u, c, d, x.x, x.y) && pe(x.prev, x, x.next) >= 0)
        return false;
      x = x.nextZ;
    }
    return true;
  }
  function Rg(s20, t) {
    let e = s20;
    do {
      let n = e.prev, i = e.next.next;
      !Cs(n, i) && Kf(n, e, e.next, i) && wr(n, i) && wr(i, n) && (t.push(n.i, e.i, i.i), Cr(e), Cr(e.next), e = s20 = i), e = e.next;
    } while (e !== s20);
    return Bi(e);
  }
  function Ig(s20, t, e, n, i, r) {
    let a = s20;
    do {
      let o = a.next.next;
      for (;o !== a.prev; ) {
        if (a.i !== o.i && zg(a, o)) {
          let l = Qf(a, o);
          a = Bi(a, a.next), l = Bi(l, l.next), Ar(a, t, e, n, i, r, 0), Ar(l, t, e, n, i, r, 0);
          return;
        }
        o = o.next;
      }
      a = a.next;
    } while (a !== s20);
  }
  function Pg(s20, t, e, n) {
    let i = [];
    for (let r = 0, a = t.length;r < a; r++) {
      let o = t[r] * n, l = r < a - 1 ? t[r + 1] * n : s20.length, c = Jf(s20, o, l, n, false);
      c === c.next && (c.steiner = true), i.push(Bg(c));
    }
    i.sort(Lg);
    for (let r = 0;r < i.length; r++)
      e = Dg(i[r], e);
    return e;
  }
  function Lg(s20, t) {
    let e = s20.x - t.x;
    if (e === 0 && (e = s20.y - t.y, e === 0)) {
      let n = (s20.next.y - s20.y) / (s20.next.x - s20.x), i = (t.next.y - t.y) / (t.next.x - t.x);
      e = n - i;
    }
    return e;
  }
  function Dg(s20, t) {
    let e = Ug(s20, t);
    if (!e)
      return t;
    let n = Qf(e, s20);
    return Bi(n, n.next), Bi(e, e.next);
  }
  function Ug(s20, t) {
    let e = t, n = s20.x, i = s20.y, r = -1 / 0, a;
    if (Cs(s20, e))
      return e;
    do {
      if (Cs(s20, e.next))
        return e.next;
      if (i <= e.y && i >= e.next.y && e.next.y !== e.y) {
        let u = e.x + (i - e.y) * (e.next.x - e.x) / (e.next.y - e.y);
        if (u <= n && u > r && (r = u, a = e.x < e.next.x ? e : e.next, u === n))
          return a;
      }
      e = e.next;
    } while (e !== t);
    if (!a)
      return null;
    let o = a, l = a.x, c = a.y, h = 1 / 0;
    e = a;
    do {
      if (n >= e.x && e.x >= l && n !== e.x && $f(i < c ? n : r, i, l, c, i < c ? r : n, i, e.x, e.y)) {
        let u = Math.abs(i - e.y) / (n - e.x);
        wr(e, s20) && (u < h || u === h && (e.x > a.x || e.x === a.x && Ng(a, e))) && (a = e, h = u);
      }
      e = e.next;
    } while (e !== o);
    return a;
  }
  function Ng(s20, t) {
    return pe(s20.prev, s20, t.prev) < 0 && pe(t.next, s20, s20.next) < 0;
  }
  function Fg(s20, t, e, n) {
    let i = s20;
    do
      i.z === 0 && (i.z = th(i.x, i.y, t, e, n)), i.prevZ = i.prev, i.nextZ = i.next, i = i.next;
    while (i !== s20);
    i.prevZ.nextZ = null, i.prevZ = null, Og(i);
  }
  function Og(s20) {
    let t, e = 1;
    do {
      let n = s20, i;
      s20 = null;
      let r = null;
      for (t = 0;n; ) {
        t++;
        let a = n, o = 0;
        for (let c = 0;c < e && (o++, a = a.nextZ, !!a); c++)
          ;
        let l = e;
        for (;o > 0 || l > 0 && a; )
          o !== 0 && (l === 0 || !a || n.z <= a.z) ? (i = n, n = n.nextZ, o--) : (i = a, a = a.nextZ, l--), r ? r.nextZ = i : s20 = i, i.prevZ = r, r = i;
        n = a;
      }
      r.nextZ = null, e *= 2;
    } while (t > 1);
    return s20;
  }
  function th(s20, t, e, n, i) {
    return s20 = (s20 - e) * i | 0, t = (t - n) * i | 0, s20 = (s20 | s20 << 8) & 16711935, s20 = (s20 | s20 << 4) & 252645135, s20 = (s20 | s20 << 2) & 858993459, s20 = (s20 | s20 << 1) & 1431655765, t = (t | t << 8) & 16711935, t = (t | t << 4) & 252645135, t = (t | t << 2) & 858993459, t = (t | t << 1) & 1431655765, s20 | t << 1;
  }
  function Bg(s20) {
    let t = s20, e = s20;
    do
      (t.x < e.x || t.x === e.x && t.y < e.y) && (e = t), t = t.next;
    while (t !== s20);
    return e;
  }
  function $f(s20, t, e, n, i, r, a, o) {
    return (i - a) * (t - o) >= (s20 - a) * (r - o) && (s20 - a) * (n - o) >= (e - a) * (t - o) && (e - a) * (r - o) >= (i - a) * (n - o);
  }
  function er(s20, t, e, n, i, r, a, o) {
    return !(s20 === a && t === o) && $f(s20, t, e, n, i, r, a, o);
  }
  function zg(s20, t) {
    return s20.next.i !== t.i && s20.prev.i !== t.i && !kg(s20, t) && (wr(s20, t) && wr(t, s20) && Vg(s20, t) && (pe(s20.prev, s20, t.prev) || pe(s20, t.prev, t)) || Cs(s20, t) && pe(s20.prev, s20, s20.next) > 0 && pe(t.prev, t, t.next) > 0);
  }
  function pe(s20, t, e) {
    return (t.y - s20.y) * (e.x - t.x) - (t.x - s20.x) * (e.y - t.y);
  }
  function Cs(s20, t) {
    return s20.x === t.x && s20.y === t.y;
  }
  function Kf(s20, t, e, n) {
    let i = Da(pe(s20, t, e)), r = Da(pe(s20, t, n)), a = Da(pe(e, n, s20)), o = Da(pe(e, n, t));
    return !!(i !== r && a !== o || i === 0 && La(s20, e, t) || r === 0 && La(s20, n, t) || a === 0 && La(e, s20, n) || o === 0 && La(e, t, n));
  }
  function La(s20, t, e) {
    return t.x <= Math.max(s20.x, e.x) && t.x >= Math.min(s20.x, e.x) && t.y <= Math.max(s20.y, e.y) && t.y >= Math.min(s20.y, e.y);
  }
  function Da(s20) {
    return s20 > 0 ? 1 : s20 < 0 ? -1 : 0;
  }
  function kg(s20, t) {
    let e = s20;
    do {
      if (e.i !== s20.i && e.next.i !== s20.i && e.i !== t.i && e.next.i !== t.i && Kf(e, e.next, s20, t))
        return true;
      e = e.next;
    } while (e !== s20);
    return false;
  }
  function wr(s20, t) {
    return pe(s20.prev, s20, s20.next) < 0 ? pe(s20, t, s20.next) >= 0 && pe(s20, s20.prev, t) >= 0 : pe(s20, t, s20.prev) < 0 || pe(s20, s20.next, t) < 0;
  }
  function Vg(s20, t) {
    let e = s20, n = false, i = (s20.x + t.x) / 2, r = (s20.y + t.y) / 2;
    do
      e.y > r != e.next.y > r && e.next.y !== e.y && i < (e.next.x - e.x) * (r - e.y) / (e.next.y - e.y) + e.x && (n = !n), e = e.next;
    while (e !== s20);
    return n;
  }
  function Qf(s20, t) {
    let e = eh(s20.i, s20.x, s20.y), n = eh(t.i, t.x, t.y), i = s20.next, r = t.prev;
    return s20.next = t, t.prev = s20, e.next = i, i.prev = e, n.next = e, e.prev = n, r.next = n, n.prev = r, n;
  }
  function wd(s20, t, e, n) {
    let i = eh(s20, t, e);
    return n ? (i.next = n.next, i.prev = n, n.next.prev = i, n.next = i) : (i.prev = i, i.next = i), i;
  }
  function Cr(s20) {
    s20.next.prev = s20.prev, s20.prev.next = s20.next, s20.prevZ && (s20.prevZ.nextZ = s20.nextZ), s20.nextZ && (s20.nextZ.prevZ = s20.prevZ);
  }
  function eh(s20, t, e) {
    return { i: s20, x: t, y: e, prev: null, next: null, z: 0, prevZ: null, nextZ: null, steiner: false };
  }
  function Hg(s20, t, e, n) {
    let i = 0;
    for (let r = t, a = e - n;r < e; r += n)
      i += (s20[a] - s20[r]) * (s20[r + 1] + s20[a + 1]), a = r;
    return i;
  }
  var nh = class {
    static triangulate(t, e, n = 2) {
      return Ag(t, e, n);
    }
  };
  var gn = class s20 {
    static area(t) {
      let e = t.length, n = 0;
      for (let i = e - 1, r = 0;r < e; i = r++)
        n += t[i].x * t[r].y - t[r].x * t[i].y;
      return n * 0.5;
    }
    static isClockWise(t) {
      return s20.area(t) < 0;
    }
    static triangulateShape(t, e) {
      let n = [], i = [], r = [];
      Cd(t), Rd(n, t);
      let a = t.length;
      e.forEach(Cd);
      for (let l = 0;l < e.length; l++)
        i.push(a), a += e[l].length, Rd(n, e[l]);
      let o = nh.triangulate(n, i);
      for (let l = 0;l < o.length; l += 3)
        r.push(o.slice(l, l + 3));
      return r;
    }
  };
  function Cd(s21) {
    let t = s21.length;
    t > 2 && s21[t - 1].equals(s21[0]) && s21.pop();
  }
  function Rd(s21, t) {
    for (let e = 0;e < t.length; e++)
      s21.push(t[e].x), s21.push(t[e].y);
  }
  var yo = class s21 extends qt {
    constructor(t = new Vn([new $(0.5, 0.5), new $(-0.5, 0.5), new $(-0.5, -0.5), new $(0.5, -0.5)]), e = {}) {
      super(), this.type = "ExtrudeGeometry", this.parameters = { shapes: t, options: e }, t = Array.isArray(t) ? t : [t];
      let n = this, i = [], r = [];
      for (let o = 0, l = t.length;o < l; o++) {
        let c = t[o];
        a(c);
      }
      this.setAttribute("position", new _t(i, 3)), this.setAttribute("uv", new _t(r, 2)), this.computeVertexNormals();
      function a(o) {
        let l = [], c = e.curveSegments !== undefined ? e.curveSegments : 12, h = e.steps !== undefined ? e.steps : 1, u = e.depth !== undefined ? e.depth : 1, d = e.bevelEnabled !== undefined ? e.bevelEnabled : true, f = e.bevelThickness !== undefined ? e.bevelThickness : 0.2, m = e.bevelSize !== undefined ? e.bevelSize : f - 0.1, _ = e.bevelOffset !== undefined ? e.bevelOffset : 0, g = e.bevelSegments !== undefined ? e.bevelSegments : 3, p = e.extrudePath, y = e.UVGenerator !== undefined ? e.UVGenerator : Gg, v, x = false, R, T, I, P;
        p && (v = p.getSpacedPoints(h), x = true, d = false, R = p.computeFrenetFrames(h, false), T = new w, I = new w, P = new w), d || (g = 0, f = 0, m = 0, _ = 0);
        let b = o.extractPoints(c), M = b.shape, L = b.holes;
        if (!gn.isClockWise(M)) {
          M = M.reverse();
          for (let A = 0, at = L.length;A < at; A++) {
            let j = L[A];
            gn.isClockWise(j) && (L[A] = j.reverse());
          }
        }
        function O(A) {
          let j = 0.000000000000000000010000000000000001, ot = A[0];
          for (let Y = 1;Y <= A.length; Y++) {
            let xt = Y % A.length, nt = A[xt], vt = nt.x - ot.x, Vt = nt.y - ot.y, C = vt * vt + Vt * Vt, S = Math.max(Math.abs(nt.x), Math.abs(nt.y), Math.abs(ot.x), Math.abs(ot.y)), F = j * S * S;
            if (C <= F) {
              A.splice(xt, 1), Y--;
              continue;
            }
            ot = nt;
          }
        }
        O(M), L.forEach(O);
        let V = L.length, Z = M;
        for (let A = 0;A < V; A++) {
          let at = L[A];
          M = M.concat(at);
        }
        function H(A, at, j) {
          return at || console.error("THREE.ExtrudeGeometry: vec does not exist"), A.clone().addScaledVector(at, j);
        }
        let et = M.length;
        function G(A, at, j) {
          let ot, Y, xt, nt = A.x - at.x, vt = A.y - at.y, Vt = j.x - A.x, C = j.y - A.y, S = nt * nt + vt * vt, F = nt * C - vt * Vt;
          if (Math.abs(F) > Number.EPSILON) {
            let W = Math.sqrt(S), K = Math.sqrt(Vt * Vt + C * C), X = at.x - vt / W, wt = at.y + nt / W, ct = j.x - C / K, Et = j.y + Vt / K, Ct = ((ct - X) * C - (Et - wt) * Vt) / (nt * C - vt * Vt);
            ot = X + nt * Ct - A.x, Y = wt + vt * Ct - A.y;
            let Q = ot * ot + Y * Y;
            if (Q <= 2)
              return new $(ot, Y);
            xt = Math.sqrt(Q / 2);
          } else {
            let W = false;
            nt > Number.EPSILON ? Vt > Number.EPSILON && (W = true) : nt < -Number.EPSILON ? Vt < -Number.EPSILON && (W = true) : Math.sign(vt) === Math.sign(C) && (W = true), W ? (ot = -vt, Y = nt, xt = Math.sqrt(S)) : (ot = nt, Y = vt, xt = Math.sqrt(S / 2));
          }
          return new $(ot / xt, Y / xt);
        }
        let lt = [];
        for (let A = 0, at = Z.length, j = at - 1, ot = A + 1;A < at; A++, j++, ot++)
          j === at && (j = 0), ot === at && (ot = 0), lt[A] = G(Z[A], Z[j], Z[ot]);
        let gt = [], bt, Wt = lt.concat();
        for (let A = 0, at = V;A < at; A++) {
          let j = L[A];
          bt = [];
          for (let ot = 0, Y = j.length, xt = Y - 1, nt = ot + 1;ot < Y; ot++, xt++, nt++)
            xt === Y && (xt = 0), nt === Y && (nt = 0), bt[ot] = G(j[ot], j[xt], j[nt]);
          gt.push(bt), Wt = Wt.concat(bt);
        }
        let Kt;
        if (g === 0)
          Kt = gn.triangulateShape(Z, L);
        else {
          let A = [], at = [];
          for (let j = 0;j < g; j++) {
            let ot = j / g, Y = f * Math.cos(ot * Math.PI / 2), xt = m * Math.sin(ot * Math.PI / 2) + _;
            for (let nt = 0, vt = Z.length;nt < vt; nt++) {
              let Vt = H(Z[nt], lt[nt], xt);
              Yt(Vt.x, Vt.y, -Y), ot === 0 && A.push(Vt);
            }
            for (let nt = 0, vt = V;nt < vt; nt++) {
              let Vt = L[nt];
              bt = gt[nt];
              let C = [];
              for (let S = 0, F = Vt.length;S < F; S++) {
                let W = H(Vt[S], bt[S], xt);
                Yt(W.x, W.y, -Y), ot === 0 && C.push(W);
              }
              ot === 0 && at.push(C);
            }
          }
          Kt = gn.triangulateShape(A, at);
        }
        let q = Kt.length, rt = m + _;
        for (let A = 0;A < et; A++) {
          let at = d ? H(M[A], Wt[A], rt) : M[A];
          x ? (I.copy(R.normals[0]).multiplyScalar(at.x), T.copy(R.binormals[0]).multiplyScalar(at.y), P.copy(v[0]).add(I).add(T), Yt(P.x, P.y, P.z)) : Yt(at.x, at.y, 0);
        }
        for (let A = 1;A <= h; A++)
          for (let at = 0;at < et; at++) {
            let j = d ? H(M[at], Wt[at], rt) : M[at];
            x ? (I.copy(R.normals[A]).multiplyScalar(j.x), T.copy(R.binormals[A]).multiplyScalar(j.y), P.copy(v[A]).add(I).add(T), Yt(P.x, P.y, P.z)) : Yt(j.x, j.y, u / h * A);
          }
        for (let A = g - 1;A >= 0; A--) {
          let at = A / g, j = f * Math.cos(at * Math.PI / 2), ot = m * Math.sin(at * Math.PI / 2) + _;
          for (let Y = 0, xt = Z.length;Y < xt; Y++) {
            let nt = H(Z[Y], lt[Y], ot);
            Yt(nt.x, nt.y, u + j);
          }
          for (let Y = 0, xt = L.length;Y < xt; Y++) {
            let nt = L[Y];
            bt = gt[Y];
            for (let vt = 0, Vt = nt.length;vt < Vt; vt++) {
              let C = H(nt[vt], bt[vt], ot);
              x ? Yt(C.x, C.y + v[h - 1].y, v[h - 1].x + j) : Yt(C.x, C.y, u + j);
            }
          }
        }
        Rt(), pt();
        function Rt() {
          let A = i.length / 3;
          if (d) {
            let at = 0, j = et * at;
            for (let ot = 0;ot < q; ot++) {
              let Y = Kt[ot];
              Lt(Y[2] + j, Y[1] + j, Y[0] + j);
            }
            at = h + g * 2, j = et * at;
            for (let ot = 0;ot < q; ot++) {
              let Y = Kt[ot];
              Lt(Y[0] + j, Y[1] + j, Y[2] + j);
            }
          } else {
            for (let at = 0;at < q; at++) {
              let j = Kt[at];
              Lt(j[2], j[1], j[0]);
            }
            for (let at = 0;at < q; at++) {
              let j = Kt[at];
              Lt(j[0] + et * h, j[1] + et * h, j[2] + et * h);
            }
          }
          n.addGroup(A, i.length / 3 - A, 0);
        }
        function pt() {
          let A = i.length / 3, at = 0;
          It(Z, at), at += Z.length;
          for (let j = 0, ot = L.length;j < ot; j++) {
            let Y = L[j];
            It(Y, at), at += Y.length;
          }
          n.addGroup(A, i.length / 3 - A, 1);
        }
        function It(A, at) {
          let j = A.length;
          for (;--j >= 0; ) {
            let ot = j, Y = j - 1;
            Y < 0 && (Y = A.length - 1);
            for (let xt = 0, nt = h + g * 2;xt < nt; xt++) {
              let vt = et * xt, Vt = et * (xt + 1), C = at + ot + vt, S = at + Y + vt, F = at + Y + Vt, W = at + ot + Vt;
              ce(C, S, F, W);
            }
          }
        }
        function Yt(A, at, j) {
          l.push(A), l.push(at), l.push(j);
        }
        function Lt(A, at, j) {
          jt(A), jt(at), jt(j);
          let ot = i.length / 3, Y = y.generateTopUV(n, i, ot - 3, ot - 2, ot - 1);
          Zt(Y[0]), Zt(Y[1]), Zt(Y[2]);
        }
        function ce(A, at, j, ot) {
          jt(A), jt(at), jt(ot), jt(at), jt(j), jt(ot);
          let Y = i.length / 3, xt = y.generateSideWallUV(n, i, Y - 6, Y - 3, Y - 2, Y - 1);
          Zt(xt[0]), Zt(xt[1]), Zt(xt[3]), Zt(xt[1]), Zt(xt[2]), Zt(xt[3]);
        }
        function jt(A) {
          i.push(l[A * 3 + 0]), i.push(l[A * 3 + 1]), i.push(l[A * 3 + 2]);
        }
        function Zt(A) {
          r.push(A.x), r.push(A.y);
        }
      }
    }
    copy(t) {
      return super.copy(t), this.parameters = Object.assign({}, t.parameters), this;
    }
    toJSON() {
      let t = super.toJSON(), e = this.parameters.shapes, n = this.parameters.options;
      return Wg(e, n, t);
    }
    static fromJSON(t, e) {
      let n = [];
      for (let r = 0, a = t.shapes.length;r < a; r++) {
        let o = e[t.shapes[r]];
        n.push(o);
      }
      let i = t.options.extrudePath;
      return i !== undefined && (t.options.extrudePath = new xo[i.type]().fromJSON(i)), new s21(n, t.options);
    }
  };
  var Gg = { generateTopUV: function(s22, t, e, n, i) {
    let r = t[e * 3], a = t[e * 3 + 1], o = t[n * 3], l = t[n * 3 + 1], c = t[i * 3], h = t[i * 3 + 1];
    return [new $(r, a), new $(o, l), new $(c, h)];
  }, generateSideWallUV: function(s22, t, e, n, i, r) {
    let a = t[e * 3], o = t[e * 3 + 1], l = t[e * 3 + 2], c = t[n * 3], h = t[n * 3 + 1], u = t[n * 3 + 2], d = t[i * 3], f = t[i * 3 + 1], m = t[i * 3 + 2], _ = t[r * 3], g = t[r * 3 + 1], p = t[r * 3 + 2];
    return Math.abs(o - h) < Math.abs(a - c) ? [new $(a, 1 - l), new $(c, 1 - u), new $(d, 1 - m), new $(_, 1 - p)] : [new $(o, 1 - l), new $(h, 1 - u), new $(f, 1 - m), new $(g, 1 - p)];
  } };
  function Wg(s22, t, e) {
    if (e.shapes = [], Array.isArray(s22))
      for (let n = 0, i = s22.length;n < i; n++) {
        let r = s22[n];
        e.shapes.push(r.uuid);
      }
    else
      e.shapes.push(s22.uuid);
    return e.options = Object.assign({}, t), t.extrudePath !== undefined && (e.options.extrudePath = t.extrudePath.toJSON()), e;
  }
  var Mo = class s22 extends li {
    constructor(t = 1, e = 0) {
      let n = (1 + Math.sqrt(5)) / 2, i = [-1, n, 0, 1, n, 0, -1, -n, 0, 1, -n, 0, 0, -1, n, 0, 1, n, 0, -1, -n, 0, 1, -n, n, 0, -1, n, 0, 1, -n, 0, -1, -n, 0, 1], r = [0, 11, 5, 0, 5, 1, 0, 1, 7, 0, 7, 10, 0, 10, 11, 1, 5, 9, 5, 11, 4, 11, 10, 2, 10, 7, 6, 7, 1, 8, 3, 9, 4, 3, 4, 2, 3, 2, 6, 3, 6, 8, 3, 8, 9, 4, 9, 5, 2, 4, 11, 6, 2, 10, 8, 6, 7, 9, 8, 1];
      super(i, r, t, e), this.type = "IcosahedronGeometry", this.parameters = { radius: t, detail: e };
    }
    static fromJSON(t) {
      return new s22(t.radius, t.detail);
    }
  };
  var So = class s23 extends qt {
    constructor(t = [new $(0, -0.5), new $(0.5, 0), new $(0, 0.5)], e = 12, n = 0, i = Math.PI * 2) {
      super(), this.type = "LatheGeometry", this.parameters = { points: t, segments: e, phiStart: n, phiLength: i }, e = Math.floor(e), i = kt(i, 0, Math.PI * 2);
      let r = [], a = [], o = [], l = [], c = [], h = 1 / e, u = new w, d = new $, f = new w, m = new w, _ = new w, g = 0, p = 0;
      for (let y = 0;y <= t.length - 1; y++)
        switch (y) {
          case 0:
            g = t[y + 1].x - t[y].x, p = t[y + 1].y - t[y].y, f.x = p * 1, f.y = -g, f.z = p * 0, _.copy(f), f.normalize(), l.push(f.x, f.y, f.z);
            break;
          case t.length - 1:
            l.push(_.x, _.y, _.z);
            break;
          default:
            g = t[y + 1].x - t[y].x, p = t[y + 1].y - t[y].y, f.x = p * 1, f.y = -g, f.z = p * 0, m.copy(f), f.x += _.x, f.y += _.y, f.z += _.z, f.normalize(), l.push(f.x, f.y, f.z), _.copy(m);
        }
      for (let y = 0;y <= e; y++) {
        let v = n + y * h * i, x = Math.sin(v), R = Math.cos(v);
        for (let T = 0;T <= t.length - 1; T++) {
          u.x = t[T].x * x, u.y = t[T].y, u.z = t[T].x * R, a.push(u.x, u.y, u.z), d.x = y / e, d.y = T / (t.length - 1), o.push(d.x, d.y);
          let I = l[3 * T + 0] * x, P = l[3 * T + 1], b = l[3 * T + 0] * R;
          c.push(I, P, b);
        }
      }
      for (let y = 0;y < e; y++)
        for (let v = 0;v < t.length - 1; v++) {
          let x = v + y * t.length, R = x, T = x + t.length, I = x + t.length + 1, P = x + 1;
          r.push(R, T, P), r.push(I, P, T);
        }
      this.setIndex(r), this.setAttribute("position", new _t(a, 3)), this.setAttribute("uv", new _t(o, 2)), this.setAttribute("normal", new _t(c, 3));
    }
    copy(t) {
      return super.copy(t), this.parameters = Object.assign({}, t.parameters), this;
    }
    static fromJSON(t) {
      return new s23(t.points, t.segments, t.phiStart, t.phiLength);
    }
  };
  var Rr = class s24 extends li {
    constructor(t = 1, e = 0) {
      let n = [1, 0, 0, -1, 0, 0, 0, 1, 0, 0, -1, 0, 0, 0, 1, 0, 0, -1], i = [0, 2, 4, 0, 4, 3, 0, 3, 5, 0, 5, 2, 1, 2, 5, 1, 5, 3, 1, 3, 4, 1, 4, 2];
      super(n, i, t, e), this.type = "OctahedronGeometry", this.parameters = { radius: t, detail: e };
    }
    static fromJSON(t) {
      return new s24(t.radius, t.detail);
    }
  };
  var Rs = class s25 extends qt {
    constructor(t = 1, e = 1, n = 1, i = 1) {
      super(), this.type = "PlaneGeometry", this.parameters = { width: t, height: e, widthSegments: n, heightSegments: i };
      let r = t / 2, a = e / 2, o = Math.floor(n), l = Math.floor(i), c = o + 1, h = l + 1, u = t / o, d = e / l, f = [], m = [], _ = [], g = [];
      for (let p = 0;p < h; p++) {
        let y = p * d - a;
        for (let v = 0;v < c; v++) {
          let x = v * u - r;
          m.push(x, -y, 0), _.push(0, 0, 1), g.push(v / o), g.push(1 - p / l);
        }
      }
      for (let p = 0;p < l; p++)
        for (let y = 0;y < o; y++) {
          let v = y + c * p, x = y + c * (p + 1), R = y + 1 + c * (p + 1), T = y + 1 + c * p;
          f.push(v, x, T), f.push(x, R, T);
        }
      this.setIndex(f), this.setAttribute("position", new _t(m, 3)), this.setAttribute("normal", new _t(_, 3)), this.setAttribute("uv", new _t(g, 2));
    }
    copy(t) {
      return super.copy(t), this.parameters = Object.assign({}, t.parameters), this;
    }
    static fromJSON(t) {
      return new s25(t.width, t.height, t.widthSegments, t.heightSegments);
    }
  };
  var bo = class s26 extends qt {
    constructor(t = 0.5, e = 1, n = 32, i = 1, r = 0, a = Math.PI * 2) {
      super(), this.type = "RingGeometry", this.parameters = { innerRadius: t, outerRadius: e, thetaSegments: n, phiSegments: i, thetaStart: r, thetaLength: a }, n = Math.max(3, n), i = Math.max(1, i);
      let o = [], l = [], c = [], h = [], u = t, d = (e - t) / i, f = new w, m = new $;
      for (let _ = 0;_ <= i; _++) {
        for (let g = 0;g <= n; g++) {
          let p = r + g / n * a;
          f.x = u * Math.cos(p), f.y = u * Math.sin(p), l.push(f.x, f.y, f.z), c.push(0, 0, 1), m.x = (f.x / e + 1) / 2, m.y = (f.y / e + 1) / 2, h.push(m.x, m.y);
        }
        u += d;
      }
      for (let _ = 0;_ < i; _++) {
        let g = _ * (n + 1);
        for (let p = 0;p < n; p++) {
          let y = p + g, v = y, x = y + n + 1, R = y + n + 2, T = y + 1;
          o.push(v, x, T), o.push(x, R, T);
        }
      }
      this.setIndex(o), this.setAttribute("position", new _t(l, 3)), this.setAttribute("normal", new _t(c, 3)), this.setAttribute("uv", new _t(h, 2));
    }
    copy(t) {
      return super.copy(t), this.parameters = Object.assign({}, t.parameters), this;
    }
    static fromJSON(t) {
      return new s26(t.innerRadius, t.outerRadius, t.thetaSegments, t.phiSegments, t.thetaStart, t.thetaLength);
    }
  };
  var Eo = class s27 extends qt {
    constructor(t = new Vn([new $(0, 0.5), new $(-0.5, -0.5), new $(0.5, -0.5)]), e = 12) {
      super(), this.type = "ShapeGeometry", this.parameters = { shapes: t, curveSegments: e };
      let n = [], i = [], r = [], a = [], o = 0, l = 0;
      if (Array.isArray(t) === false)
        c(t);
      else
        for (let h = 0;h < t.length; h++)
          c(t[h]), this.addGroup(o, l, h), o += l, l = 0;
      this.setIndex(n), this.setAttribute("position", new _t(i, 3)), this.setAttribute("normal", new _t(r, 3)), this.setAttribute("uv", new _t(a, 2));
      function c(h) {
        let u = i.length / 3, d = h.extractPoints(e), f = d.shape, m = d.holes;
        gn.isClockWise(f) === false && (f = f.reverse());
        for (let g = 0, p = m.length;g < p; g++) {
          let y = m[g];
          gn.isClockWise(y) === true && (m[g] = y.reverse());
        }
        let _ = gn.triangulateShape(f, m);
        for (let g = 0, p = m.length;g < p; g++) {
          let y = m[g];
          f = f.concat(y);
        }
        for (let g = 0, p = f.length;g < p; g++) {
          let y = f[g];
          i.push(y.x, y.y, 0), r.push(0, 0, 1), a.push(y.x, y.y);
        }
        for (let g = 0, p = _.length;g < p; g++) {
          let y = _[g], v = y[0] + u, x = y[1] + u, R = y[2] + u;
          n.push(v, x, R), l += 3;
        }
      }
    }
    copy(t) {
      return super.copy(t), this.parameters = Object.assign({}, t.parameters), this;
    }
    toJSON() {
      let t = super.toJSON(), e = this.parameters.shapes;
      return Xg(e, t);
    }
    static fromJSON(t, e) {
      let n = [];
      for (let i = 0, r = t.shapes.length;i < r; i++) {
        let a = e[t.shapes[i]];
        n.push(a);
      }
      return new s27(n, t.curveSegments);
    }
  };
  function Xg(s28, t) {
    if (t.shapes = [], Array.isArray(s28))
      for (let e = 0, n = s28.length;e < n; e++) {
        let i = s28[e];
        t.shapes.push(i.uuid);
      }
    else
      t.shapes.push(s28.uuid);
    return t;
  }
  var Ir = class s28 extends qt {
    constructor(t = 1, e = 32, n = 16, i = 0, r = Math.PI * 2, a = 0, o = Math.PI) {
      super(), this.type = "SphereGeometry", this.parameters = { radius: t, widthSegments: e, heightSegments: n, phiStart: i, phiLength: r, thetaStart: a, thetaLength: o }, e = Math.max(3, Math.floor(e)), n = Math.max(2, Math.floor(n));
      let l = Math.min(a + o, Math.PI), c = 0, h = [], u = new w, d = new w, f = [], m = [], _ = [], g = [];
      for (let p = 0;p <= n; p++) {
        let y = [], v = p / n, x = 0;
        p === 0 && a === 0 ? x = 0.5 / e : p === n && l === Math.PI && (x = -0.5 / e);
        for (let R = 0;R <= e; R++) {
          let T = R / e;
          u.x = -t * Math.cos(i + T * r) * Math.sin(a + v * o), u.y = t * Math.cos(a + v * o), u.z = t * Math.sin(i + T * r) * Math.sin(a + v * o), m.push(u.x, u.y, u.z), d.copy(u).normalize(), _.push(d.x, d.y, d.z), g.push(T + x, 1 - v), y.push(c++);
        }
        h.push(y);
      }
      for (let p = 0;p < n; p++)
        for (let y = 0;y < e; y++) {
          let v = h[p][y + 1], x = h[p][y], R = h[p + 1][y], T = h[p + 1][y + 1];
          (p !== 0 || a > 0) && f.push(v, x, T), (p !== n - 1 || l < Math.PI) && f.push(x, R, T);
        }
      this.setIndex(f), this.setAttribute("position", new _t(m, 3)), this.setAttribute("normal", new _t(_, 3)), this.setAttribute("uv", new _t(g, 2));
    }
    copy(t) {
      return super.copy(t), this.parameters = Object.assign({}, t.parameters), this;
    }
    static fromJSON(t) {
      return new s28(t.radius, t.widthSegments, t.heightSegments, t.phiStart, t.phiLength, t.thetaStart, t.thetaLength);
    }
  };
  var To = class s29 extends li {
    constructor(t = 1, e = 0) {
      let n = [1, 1, 1, -1, -1, 1, -1, 1, -1, 1, -1, -1], i = [2, 1, 0, 0, 3, 2, 1, 3, 0, 2, 3, 1];
      super(n, i, t, e), this.type = "TetrahedronGeometry", this.parameters = { radius: t, detail: e };
    }
    static fromJSON(t) {
      return new s29(t.radius, t.detail);
    }
  };
  var Ao = class s30 extends qt {
    constructor(t = 1, e = 0.4, n = 12, i = 48, r = Math.PI * 2) {
      super(), this.type = "TorusGeometry", this.parameters = { radius: t, tube: e, radialSegments: n, tubularSegments: i, arc: r }, n = Math.floor(n), i = Math.floor(i);
      let a = [], o = [], l = [], c = [], h = new w, u = new w, d = new w;
      for (let f = 0;f <= n; f++)
        for (let m = 0;m <= i; m++) {
          let _ = m / i * r, g = f / n * Math.PI * 2;
          u.x = (t + e * Math.cos(g)) * Math.cos(_), u.y = (t + e * Math.cos(g)) * Math.sin(_), u.z = e * Math.sin(g), o.push(u.x, u.y, u.z), h.x = t * Math.cos(_), h.y = t * Math.sin(_), d.subVectors(u, h).normalize(), l.push(d.x, d.y, d.z), c.push(m / i), c.push(f / n);
        }
      for (let f = 1;f <= n; f++)
        for (let m = 1;m <= i; m++) {
          let _ = (i + 1) * f + m - 1, g = (i + 1) * (f - 1) + m - 1, p = (i + 1) * (f - 1) + m, y = (i + 1) * f + m;
          a.push(_, g, y), a.push(g, p, y);
        }
      this.setIndex(a), this.setAttribute("position", new _t(o, 3)), this.setAttribute("normal", new _t(l, 3)), this.setAttribute("uv", new _t(c, 2));
    }
    copy(t) {
      return super.copy(t), this.parameters = Object.assign({}, t.parameters), this;
    }
    static fromJSON(t) {
      return new s30(t.radius, t.tube, t.radialSegments, t.tubularSegments, t.arc);
    }
  };
  var wo = class s31 extends qt {
    constructor(t = 1, e = 0.4, n = 64, i = 8, r = 2, a = 3) {
      super(), this.type = "TorusKnotGeometry", this.parameters = { radius: t, tube: e, tubularSegments: n, radialSegments: i, p: r, q: a }, n = Math.floor(n), i = Math.floor(i);
      let o = [], l = [], c = [], h = [], u = new w, d = new w, f = new w, m = new w, _ = new w, g = new w, p = new w;
      for (let v = 0;v <= n; ++v) {
        let x = v / n * r * Math.PI * 2;
        y(x, r, a, t, f), y(x + 0.01, r, a, t, m), g.subVectors(m, f), p.addVectors(m, f), _.crossVectors(g, p), p.crossVectors(_, g), _.normalize(), p.normalize();
        for (let R = 0;R <= i; ++R) {
          let T = R / i * Math.PI * 2, I = -e * Math.cos(T), P = e * Math.sin(T);
          u.x = f.x + (I * p.x + P * _.x), u.y = f.y + (I * p.y + P * _.y), u.z = f.z + (I * p.z + P * _.z), l.push(u.x, u.y, u.z), d.subVectors(u, f).normalize(), c.push(d.x, d.y, d.z), h.push(v / n), h.push(R / i);
        }
      }
      for (let v = 1;v <= n; v++)
        for (let x = 1;x <= i; x++) {
          let R = (i + 1) * (v - 1) + (x - 1), T = (i + 1) * v + (x - 1), I = (i + 1) * v + x, P = (i + 1) * (v - 1) + x;
          o.push(R, T, P), o.push(T, I, P);
        }
      this.setIndex(o), this.setAttribute("position", new _t(l, 3)), this.setAttribute("normal", new _t(c, 3)), this.setAttribute("uv", new _t(h, 2));
      function y(v, x, R, T, I) {
        let P = Math.cos(v), b = Math.sin(v), M = R / x * v, L = Math.cos(M);
        I.x = T * (2 + L) * 0.5 * P, I.y = T * (2 + L) * b * 0.5, I.z = T * Math.sin(M) * 0.5;
      }
    }
    copy(t) {
      return super.copy(t), this.parameters = Object.assign({}, t.parameters), this;
    }
    static fromJSON(t) {
      return new s31(t.radius, t.tube, t.tubularSegments, t.radialSegments, t.p, t.q);
    }
  };
  var Co = class s32 extends qt {
    constructor(t = new Er(new w(-1, -1, 0), new w(-1, 1, 0), new w(1, 1, 0)), e = 64, n = 1, i = 8, r = false) {
      super(), this.type = "TubeGeometry", this.parameters = { path: t, tubularSegments: e, radius: n, radialSegments: i, closed: r };
      let a = t.computeFrenetFrames(e, r);
      this.tangents = a.tangents, this.normals = a.normals, this.binormals = a.binormals;
      let o = new w, l = new w, c = new $, h = new w, u = [], d = [], f = [], m = [];
      _(), this.setIndex(m), this.setAttribute("position", new _t(u, 3)), this.setAttribute("normal", new _t(d, 3)), this.setAttribute("uv", new _t(f, 2));
      function _() {
        for (let v = 0;v < e; v++)
          g(v);
        g(r === false ? e : 0), y(), p();
      }
      function g(v) {
        h = t.getPointAt(v / e, h);
        let x = a.normals[v], R = a.binormals[v];
        for (let T = 0;T <= i; T++) {
          let I = T / i * Math.PI * 2, P = Math.sin(I), b = -Math.cos(I);
          l.x = b * x.x + P * R.x, l.y = b * x.y + P * R.y, l.z = b * x.z + P * R.z, l.normalize(), d.push(l.x, l.y, l.z), o.x = h.x + n * l.x, o.y = h.y + n * l.y, o.z = h.z + n * l.z, u.push(o.x, o.y, o.z);
        }
      }
      function p() {
        for (let v = 1;v <= e; v++)
          for (let x = 1;x <= i; x++) {
            let R = (i + 1) * (v - 1) + (x - 1), T = (i + 1) * v + (x - 1), I = (i + 1) * v + x, P = (i + 1) * (v - 1) + x;
            m.push(R, T, P), m.push(T, I, P);
          }
      }
      function y() {
        for (let v = 0;v <= e; v++)
          for (let x = 0;x <= i; x++)
            c.x = v / e, c.y = x / i, f.push(c.x, c.y);
      }
    }
    copy(t) {
      return super.copy(t), this.parameters = Object.assign({}, t.parameters), this;
    }
    toJSON() {
      let t = super.toJSON();
      return t.path = this.parameters.path.toJSON(), t;
    }
    static fromJSON(t) {
      return new s32(new xo[t.path.type]().fromJSON(t.path), t.tubularSegments, t.radius, t.radialSegments, t.closed);
    }
  };
  var Ro = class extends qt {
    constructor(t = null) {
      if (super(), this.type = "WireframeGeometry", this.parameters = { geometry: t }, t !== null) {
        let e = [], n = new Set, i = new w, r = new w;
        if (t.index !== null) {
          let a = t.attributes.position, o = t.index, l = t.groups;
          l.length === 0 && (l = [{ start: 0, count: o.count, materialIndex: 0 }]);
          for (let c = 0, h = l.length;c < h; ++c) {
            let u = l[c], d = u.start, f = u.count;
            for (let m = d, _ = d + f;m < _; m += 3)
              for (let g = 0;g < 3; g++) {
                let p = o.getX(m + g), y = o.getX(m + (g + 1) % 3);
                i.fromBufferAttribute(a, p), r.fromBufferAttribute(a, y), Id(i, r, n) === true && (e.push(i.x, i.y, i.z), e.push(r.x, r.y, r.z));
              }
          }
        } else {
          let a = t.attributes.position;
          for (let o = 0, l = a.count / 3;o < l; o++)
            for (let c = 0;c < 3; c++) {
              let h = 3 * o + c, u = 3 * o + (c + 1) % 3;
              i.fromBufferAttribute(a, h), r.fromBufferAttribute(a, u), Id(i, r, n) === true && (e.push(i.x, i.y, i.z), e.push(r.x, r.y, r.z));
            }
        }
        this.setAttribute("position", new _t(e, 3));
      }
    }
    copy(t) {
      return super.copy(t), this.parameters = Object.assign({}, t.parameters), this;
    }
  };
  function Id(s33, t, e) {
    let n = `${s33.x},${s33.y},${s33.z}-${t.x},${t.y},${t.z}`, i = `${t.x},${t.y},${t.z}-${s33.x},${s33.y},${s33.z}`;
    return e.has(n) === true || e.has(i) === true ? false : (e.add(n), e.add(i), true);
  }
  var Pd = Object.freeze({ __proto__: null, BoxGeometry: Ni, CapsuleGeometry: co, CircleGeometry: ho, ConeGeometry: yr, CylinderGeometry: vr, DodecahedronGeometry: uo, EdgesGeometry: fo, ExtrudeGeometry: yo, IcosahedronGeometry: Mo, LatheGeometry: So, OctahedronGeometry: Rr, PlaneGeometry: Rs, PolyhedronGeometry: li, RingGeometry: bo, ShapeGeometry: Eo, SphereGeometry: Ir, TetrahedronGeometry: To, TorusGeometry: Ao, TorusKnotGeometry: wo, TubeGeometry: Co, WireframeGeometry: Ro });
  var Lr = class extends Ce {
    constructor(t) {
      super(), this.isMeshDepthMaterial = true, this.type = "MeshDepthMaterial", this.depthPacking = Lf, this.map = null, this.alphaMap = null, this.displacementMap = null, this.displacementScale = 1, this.displacementBias = 0, this.wireframe = false, this.wireframeLinewidth = 1, this.setValues(t);
    }
    copy(t) {
      return super.copy(t), this.depthPacking = t.depthPacking, this.map = t.map, this.alphaMap = t.alphaMap, this.displacementMap = t.displacementMap, this.displacementScale = t.displacementScale, this.displacementBias = t.displacementBias, this.wireframe = t.wireframe, this.wireframeLinewidth = t.wireframeLinewidth, this;
    }
  };
  var Dr = class extends Ce {
    constructor(t) {
      super(), this.isMeshDistanceMaterial = true, this.type = "MeshDistanceMaterial", this.map = null, this.alphaMap = null, this.displacementMap = null, this.displacementScale = 1, this.displacementBias = 0, this.setValues(t);
    }
    copy(t) {
      return super.copy(t), this.map = t.map, this.alphaMap = t.alphaMap, this.displacementMap = t.displacementMap, this.displacementScale = t.displacementScale, this.displacementBias = t.displacementBias, this;
    }
  };
  function Ci(s33, t) {
    return !s33 || s33.constructor === t ? s33 : typeof t.BYTES_PER_ELEMENT == "number" ? new t(s33) : Array.prototype.slice.call(s33);
  }
  function jf(s33) {
    return ArrayBuffer.isView(s33) && !(s33 instanceof DataView);
  }
  function tp(s33) {
    function t(i, r) {
      return s33[i] - s33[r];
    }
    let e = s33.length, n = new Array(e);
    for (let i = 0;i !== e; ++i)
      n[i] = i;
    return n.sort(t), n;
  }
  function ih(s33, t, e) {
    let n = s33.length, i = new s33.constructor(n);
    for (let r = 0, a = 0;a !== n; ++r) {
      let o = e[r] * t;
      for (let l = 0;l !== t; ++l)
        i[a++] = s33[o + l];
    }
    return i;
  }
  function xu(s33, t, e, n) {
    let i = 1, r = s33[0];
    for (;r !== undefined && r[n] === undefined; )
      r = s33[i++];
    if (r === undefined)
      return;
    let a = r[n];
    if (a !== undefined)
      if (Array.isArray(a))
        do
          a = r[n], a !== undefined && (t.push(r.time), e.push(...a)), r = s33[i++];
        while (r !== undefined);
      else if (a.toArray !== undefined)
        do
          a = r[n], a !== undefined && (t.push(r.time), a.toArray(e, e.length)), r = s33[i++];
        while (r !== undefined);
      else
        do
          a = r[n], a !== undefined && (t.push(r.time), e.push(a)), r = s33[i++];
        while (r !== undefined);
  }
  var zi = class {
    constructor(t, e, n, i) {
      this.parameterPositions = t, this._cachedIndex = 0, this.resultBuffer = i !== undefined ? i : new e.constructor(n), this.sampleValues = e, this.valueSize = n, this.settings = null, this.DefaultSettings_ = {};
    }
    evaluate(t) {
      let e = this.parameterPositions, n = this._cachedIndex, i = e[n], r = e[n - 1];
      t: {
        e: {
          let a;
          n: {
            i:
              if (!(t < i)) {
                for (let o = n + 2;; ) {
                  if (i === undefined) {
                    if (t < r)
                      break i;
                    return n = e.length, this._cachedIndex = n, this.copySampleValue_(n - 1);
                  }
                  if (n === o)
                    break;
                  if (r = i, i = e[++n], t < i)
                    break e;
                }
                a = e.length;
                break n;
              }
            if (!(t >= r)) {
              let o = e[1];
              t < o && (n = 2, r = o);
              for (let l = n - 2;; ) {
                if (r === undefined)
                  return this._cachedIndex = 0, this.copySampleValue_(0);
                if (n === l)
                  break;
                if (i = r, r = e[--n - 1], t >= r)
                  break e;
              }
              a = n, n = 0;
              break n;
            }
            break t;
          }
          for (;n < a; ) {
            let o = n + a >>> 1;
            t < e[o] ? a = o : n = o + 1;
          }
          if (i = e[n], r = e[n - 1], r === undefined)
            return this._cachedIndex = 0, this.copySampleValue_(0);
          if (i === undefined)
            return n = e.length, this._cachedIndex = n, this.copySampleValue_(n - 1);
        }
        this._cachedIndex = n, this.intervalChanged_(n, r, i);
      }
      return this.interpolate_(n, r, t, i);
    }
    getSettings_() {
      return this.settings || this.DefaultSettings_;
    }
    copySampleValue_(t) {
      let e = this.resultBuffer, n = this.sampleValues, i = this.valueSize, r = t * i;
      for (let a = 0;a !== i; ++a)
        e[a] = n[r + a];
      return e;
    }
    interpolate_() {
      throw new Error("call to abstract method");
    }
    intervalChanged_() {}
  };
  var zo = class extends zi {
    constructor(t, e, n, i) {
      super(t, e, n, i), this._weightPrev = -0, this._offsetPrev = -0, this._weightNext = -0, this._offsetNext = -0, this.DefaultSettings_ = { endingStart: Ai, endingEnd: Ai };
    }
    intervalChanged_(t, e, n) {
      let i = this.parameterPositions, r = t - 2, a = t + 1, o = i[r], l = i[a];
      if (o === undefined)
        switch (this.getSettings_().endingStart) {
          case wi:
            r = t, o = 2 * e - n;
            break;
          case lr:
            r = i.length - 2, o = e + i[r] - i[r + 1];
            break;
          default:
            r = t, o = n;
        }
      if (l === undefined)
        switch (this.getSettings_().endingEnd) {
          case wi:
            a = t, l = 2 * n - e;
            break;
          case lr:
            a = 1, l = n + i[1] - i[0];
            break;
          default:
            a = t - 1, l = e;
        }
      let c = (n - e) * 0.5, h = this.valueSize;
      this._weightPrev = c / (e - o), this._weightNext = c / (l - n), this._offsetPrev = r * h, this._offsetNext = a * h;
    }
    interpolate_(t, e, n, i) {
      let r = this.resultBuffer, a = this.sampleValues, o = this.valueSize, l = t * o, c = l - o, h = this._offsetPrev, u = this._offsetNext, d = this._weightPrev, f = this._weightNext, m = (n - e) / (i - e), _ = m * m, g = _ * m, p = -d * g + 2 * d * _ - d * m, y = (1 + d) * g + (-1.5 - 2 * d) * _ + (-0.5 + d) * m + 1, v = (-1 - f) * g + (1.5 + f) * _ + 0.5 * m, x = f * g - f * _;
      for (let R = 0;R !== o; ++R)
        r[R] = p * a[h + R] + y * a[c + R] + v * a[l + R] + x * a[u + R];
      return r;
    }
  };
  var Ur = class extends zi {
    constructor(t, e, n, i) {
      super(t, e, n, i);
    }
    interpolate_(t, e, n, i) {
      let r = this.resultBuffer, a = this.sampleValues, o = this.valueSize, l = t * o, c = l - o, h = (n - e) / (i - e), u = 1 - h;
      for (let d = 0;d !== o; ++d)
        r[d] = a[c + d] * u + a[l + d] * h;
      return r;
    }
  };
  var ko = class extends zi {
    constructor(t, e, n, i) {
      super(t, e, n, i);
    }
    interpolate_(t) {
      return this.copySampleValue_(t - 1);
    }
  };
  var Ye = class {
    constructor(t, e, n, i) {
      if (t === undefined)
        throw new Error("THREE.KeyframeTrack: track name is undefined");
      if (e === undefined || e.length === 0)
        throw new Error("THREE.KeyframeTrack: no keyframes in track named " + t);
      this.name = t, this.times = Ci(e, this.TimeBufferType), this.values = Ci(n, this.ValueBufferType), this.setInterpolation(i || this.DefaultInterpolation);
    }
    static toJSON(t) {
      let e = t.constructor, n;
      if (e.toJSON !== this.toJSON)
        n = e.toJSON(t);
      else {
        n = { name: t.name, times: Ci(t.times, Array), values: Ci(t.values, Array) };
        let i = t.getInterpolation();
        i !== t.DefaultInterpolation && (n.interpolation = i);
      }
      return n.type = t.ValueTypeName, n;
    }
    InterpolantFactoryMethodDiscrete(t) {
      return new ko(this.times, this.values, this.getValueSize(), t);
    }
    InterpolantFactoryMethodLinear(t) {
      return new Ur(this.times, this.values, this.getValueSize(), t);
    }
    InterpolantFactoryMethodSmooth(t) {
      return new zo(this.times, this.values, this.getValueSize(), t);
    }
    setInterpolation(t) {
      let e;
      switch (t) {
        case or:
          e = this.InterpolantFactoryMethodDiscrete;
          break;
        case Wa:
          e = this.InterpolantFactoryMethodLinear;
          break;
        case Va:
          e = this.InterpolantFactoryMethodSmooth;
          break;
      }
      if (e === undefined) {
        let n = "unsupported interpolation for " + this.ValueTypeName + " keyframe track named " + this.name;
        if (this.createInterpolant === undefined)
          if (t !== this.DefaultInterpolation)
            this.setInterpolation(this.DefaultInterpolation);
          else
            throw new Error(n);
        return console.warn("THREE.KeyframeTrack:", n), this;
      }
      return this.createInterpolant = e, this;
    }
    getInterpolation() {
      switch (this.createInterpolant) {
        case this.InterpolantFactoryMethodDiscrete:
          return or;
        case this.InterpolantFactoryMethodLinear:
          return Wa;
        case this.InterpolantFactoryMethodSmooth:
          return Va;
      }
    }
    getValueSize() {
      return this.values.length / this.times.length;
    }
    shift(t) {
      if (t !== 0) {
        let e = this.times;
        for (let n = 0, i = e.length;n !== i; ++n)
          e[n] += t;
      }
      return this;
    }
    scale(t) {
      if (t !== 1) {
        let e = this.times;
        for (let n = 0, i = e.length;n !== i; ++n)
          e[n] *= t;
      }
      return this;
    }
    trim(t, e) {
      let n = this.times, i = n.length, r = 0, a = i - 1;
      for (;r !== i && n[r] < t; )
        ++r;
      for (;a !== -1 && n[a] > e; )
        --a;
      if (++a, r !== 0 || a !== i) {
        r >= a && (a = Math.max(a, 1), r = a - 1);
        let o = this.getValueSize();
        this.times = n.slice(r, a), this.values = this.values.slice(r * o, a * o);
      }
      return this;
    }
    validate() {
      let t = true, e = this.getValueSize();
      e - Math.floor(e) !== 0 && (console.error("THREE.KeyframeTrack: Invalid value size in track.", this), t = false);
      let n = this.times, i = this.values, r = n.length;
      r === 0 && (console.error("THREE.KeyframeTrack: Track is empty.", this), t = false);
      let a = null;
      for (let o = 0;o !== r; o++) {
        let l = n[o];
        if (typeof l == "number" && isNaN(l)) {
          console.error("THREE.KeyframeTrack: Time is not a valid number.", this, o, l), t = false;
          break;
        }
        if (a !== null && a > l) {
          console.error("THREE.KeyframeTrack: Out of order keys.", this, o, l, a), t = false;
          break;
        }
        a = l;
      }
      if (i !== undefined && jf(i))
        for (let o = 0, l = i.length;o !== l; ++o) {
          let c = i[o];
          if (isNaN(c)) {
            console.error("THREE.KeyframeTrack: Value is not a valid number.", this, o, c), t = false;
            break;
          }
        }
      return t;
    }
    optimize() {
      let t = this.times.slice(), e = this.values.slice(), n = this.getValueSize(), i = this.getInterpolation() === Va, r = t.length - 1, a = 1;
      for (let o = 1;o < r; ++o) {
        let l = false, c = t[o], h = t[o + 1];
        if (c !== h && (o !== 1 || c !== t[0]))
          if (i)
            l = true;
          else {
            let u = o * n, d = u - n, f = u + n;
            for (let m = 0;m !== n; ++m) {
              let _ = e[u + m];
              if (_ !== e[d + m] || _ !== e[f + m]) {
                l = true;
                break;
              }
            }
          }
        if (l) {
          if (o !== a) {
            t[a] = t[o];
            let u = o * n, d = a * n;
            for (let f = 0;f !== n; ++f)
              e[d + f] = e[u + f];
          }
          ++a;
        }
      }
      if (r > 0) {
        t[a] = t[r];
        for (let o = r * n, l = a * n, c = 0;c !== n; ++c)
          e[l + c] = e[o + c];
        ++a;
      }
      return a !== t.length ? (this.times = t.slice(0, a), this.values = e.slice(0, a * n)) : (this.times = t, this.values = e), this;
    }
    clone() {
      let t = this.times.slice(), e = this.values.slice(), n = this.constructor, i = new n(this.name, t, e);
      return i.createInterpolant = this.createInterpolant, i;
    }
  };
  Ye.prototype.ValueTypeName = "";
  Ye.prototype.TimeBufferType = Float32Array;
  Ye.prototype.ValueBufferType = Float32Array;
  Ye.prototype.DefaultInterpolation = Wa;
  var Gn = class extends Ye {
    constructor(t, e, n) {
      super(t, e, n);
    }
  };
  Gn.prototype.ValueTypeName = "bool";
  Gn.prototype.ValueBufferType = Array;
  Gn.prototype.DefaultInterpolation = or;
  Gn.prototype.InterpolantFactoryMethodLinear = undefined;
  Gn.prototype.InterpolantFactoryMethodSmooth = undefined;
  var Nr = class extends Ye {
    constructor(t, e, n, i) {
      super(t, e, n, i);
    }
  };
  Nr.prototype.ValueTypeName = "color";
  var ki = class extends Ye {
    constructor(t, e, n, i) {
      super(t, e, n, i);
    }
  };
  ki.prototype.ValueTypeName = "number";
  var Vo = class extends zi {
    constructor(t, e, n, i) {
      super(t, e, n, i);
    }
    interpolate_(t, e, n, i) {
      let r = this.resultBuffer, a = this.sampleValues, o = this.valueSize, l = (n - e) / (i - e), c = t * o;
      for (let h = c + o;c !== h; c += 4)
        Ue.slerpFlat(r, 0, a, c - o, a, c, l);
      return r;
    }
  };
  var Vi = class extends Ye {
    constructor(t, e, n, i) {
      super(t, e, n, i);
    }
    InterpolantFactoryMethodLinear(t) {
      return new Vo(this.times, this.values, this.getValueSize(), t);
    }
  };
  Vi.prototype.ValueTypeName = "quaternion";
  Vi.prototype.InterpolantFactoryMethodSmooth = undefined;
  var Wn = class extends Ye {
    constructor(t, e, n) {
      super(t, e, n);
    }
  };
  Wn.prototype.ValueTypeName = "string";
  Wn.prototype.ValueBufferType = Array;
  Wn.prototype.DefaultInterpolation = or;
  Wn.prototype.InterpolantFactoryMethodLinear = undefined;
  Wn.prototype.InterpolantFactoryMethodSmooth = undefined;
  var Hi = class extends Ye {
    constructor(t, e, n, i) {
      super(t, e, n, i);
    }
  };
  Hi.prototype.ValueTypeName = "vector";
  var Gi = class {
    constructor(t = "", e = -1, n = [], i = Wl) {
      this.name = t, this.tracks = n, this.duration = e, this.blendMode = i, this.uuid = Qe(), this.duration < 0 && this.resetDuration();
    }
    static parse(t) {
      let e = [], n = t.tracks, i = 1 / (t.fps || 1);
      for (let a = 0, o = n.length;a !== o; ++a)
        e.push(Jg(n[a]).scale(i));
      let r = new this(t.name, t.duration, e, t.blendMode);
      return r.uuid = t.uuid, r;
    }
    static toJSON(t) {
      let e = [], n = t.tracks, i = { name: t.name, duration: t.duration, tracks: e, uuid: t.uuid, blendMode: t.blendMode };
      for (let r = 0, a = n.length;r !== a; ++r)
        e.push(Ye.toJSON(n[r]));
      return i;
    }
    static CreateFromMorphTargetSequence(t, e, n, i) {
      let r = e.length, a = [];
      for (let o = 0;o < r; o++) {
        let l = [], c = [];
        l.push((o + r - 1) % r, o, (o + 1) % r), c.push(0, 1, 0);
        let h = tp(l);
        l = ih(l, 1, h), c = ih(c, 1, h), !i && l[0] === 0 && (l.push(r), c.push(c[0])), a.push(new ki(".morphTargetInfluences[" + e[o].name + "]", l, c).scale(1 / n));
      }
      return new this(t, -1, a);
    }
    static findByName(t, e) {
      let n = t;
      if (!Array.isArray(t)) {
        let i = t;
        n = i.geometry && i.geometry.animations || i.animations;
      }
      for (let i = 0;i < n.length; i++)
        if (n[i].name === e)
          return n[i];
      return null;
    }
    static CreateClipsFromMorphTargetSequences(t, e, n) {
      let i = {}, r = /^([\w-]*?)([\d]+)$/;
      for (let o = 0, l = t.length;o < l; o++) {
        let c = t[o], h = c.name.match(r);
        if (h && h.length > 1) {
          let u = h[1], d = i[u];
          d || (i[u] = d = []), d.push(c);
        }
      }
      let a = [];
      for (let o in i)
        a.push(this.CreateFromMorphTargetSequence(o, i[o], e, n));
      return a;
    }
    static parseAnimation(t, e) {
      if (console.warn("THREE.AnimationClip: parseAnimation() is deprecated and will be removed with r185"), !t)
        return console.error("THREE.AnimationClip: No animation in JSONLoader data."), null;
      let n = function(u, d, f, m, _) {
        if (f.length !== 0) {
          let g = [], p = [];
          xu(f, g, p, m), g.length !== 0 && _.push(new u(d, g, p));
        }
      }, i = [], r = t.name || "default", a = t.fps || 30, o = t.blendMode, l = t.length || -1, c = t.hierarchy || [];
      for (let u = 0;u < c.length; u++) {
        let d = c[u].keys;
        if (!(!d || d.length === 0))
          if (d[0].morphTargets) {
            let f = {}, m;
            for (m = 0;m < d.length; m++)
              if (d[m].morphTargets)
                for (let _ = 0;_ < d[m].morphTargets.length; _++)
                  f[d[m].morphTargets[_]] = -1;
            for (let _ in f) {
              let g = [], p = [];
              for (let y = 0;y !== d[m].morphTargets.length; ++y) {
                let v = d[m];
                g.push(v.time), p.push(v.morphTarget === _ ? 1 : 0);
              }
              i.push(new ki(".morphTargetInfluence[" + _ + "]", g, p));
            }
            l = f.length * a;
          } else {
            let f = ".bones[" + e[u].name + "]";
            n(Hi, f + ".position", d, "pos", i), n(Vi, f + ".quaternion", d, "rot", i), n(Hi, f + ".scale", d, "scl", i);
          }
      }
      return i.length === 0 ? null : new this(r, l, i, o);
    }
    resetDuration() {
      let t = this.tracks, e = 0;
      for (let n = 0, i = t.length;n !== i; ++n) {
        let r = this.tracks[n];
        e = Math.max(e, r.times[r.times.length - 1]);
      }
      return this.duration = e, this;
    }
    trim() {
      for (let t = 0;t < this.tracks.length; t++)
        this.tracks[t].trim(0, this.duration);
      return this;
    }
    validate() {
      let t = true;
      for (let e = 0;e < this.tracks.length; e++)
        t = t && this.tracks[e].validate();
      return t;
    }
    optimize() {
      for (let t = 0;t < this.tracks.length; t++)
        this.tracks[t].optimize();
      return this;
    }
    clone() {
      let t = [];
      for (let e = 0;e < this.tracks.length; e++)
        t.push(this.tracks[e].clone());
      return new this.constructor(this.name, this.duration, t, this.blendMode);
    }
    toJSON() {
      return this.constructor.toJSON(this);
    }
  };
  function Zg(s33) {
    switch (s33.toLowerCase()) {
      case "scalar":
      case "double":
      case "float":
      case "number":
      case "integer":
        return ki;
      case "vector":
      case "vector2":
      case "vector3":
      case "vector4":
        return Hi;
      case "color":
        return Nr;
      case "quaternion":
        return Vi;
      case "bool":
      case "boolean":
        return Gn;
      case "string":
        return Wn;
    }
    throw new Error("THREE.KeyframeTrack: Unsupported typeName: " + s33);
  }
  function Jg(s33) {
    if (s33.type === undefined)
      throw new Error("THREE.KeyframeTrack: track type undefined, can not parse");
    let t = Zg(s33.type);
    if (s33.times === undefined) {
      let e = [], n = [];
      xu(s33.keys, e, n, "value"), s33.times = e, s33.values = n;
    }
    return t.parse !== undefined ? t.parse(s33) : new t(s33.name, s33.times, s33.values, s33.interpolation);
  }
  var Fr = class {
    constructor(t, e, n) {
      let i = this, r = false, a = 0, o = 0, l, c = [];
      this.onStart = undefined, this.onLoad = t, this.onProgress = e, this.onError = n, this.itemStart = function(h) {
        o++, r === false && i.onStart !== undefined && i.onStart(h, a, o), r = true;
      }, this.itemEnd = function(h) {
        a++, i.onProgress !== undefined && i.onProgress(h, a, o), a === o && (r = false, i.onLoad !== undefined && i.onLoad());
      }, this.itemError = function(h) {
        i.onError !== undefined && i.onError(h);
      }, this.resolveURL = function(h) {
        return l ? l(h) : h;
      }, this.setURLModifier = function(h) {
        return l = h, this;
      }, this.addHandler = function(h, u) {
        return c.push(h, u), this;
      }, this.removeHandler = function(h) {
        let u = c.indexOf(h);
        return u !== -1 && c.splice(u, 2), this;
      }, this.getHandler = function(h) {
        for (let u = 0, d = c.length;u < d; u += 2) {
          let f = c[u], m = c[u + 1];
          if (f.global && (f.lastIndex = 0), f.test(h))
            return m;
        }
        return null;
      };
    }
  };
  var ep = new Fr;
  var Ne = class {
    constructor(t) {
      this.manager = t !== undefined ? t : ep, this.crossOrigin = "anonymous", this.withCredentials = false, this.path = "", this.resourcePath = "", this.requestHeader = {};
    }
    load() {}
    loadAsync(t, e) {
      let n = this;
      return new Promise(function(i, r) {
        n.load(t, i, e, r);
      });
    }
    parse() {}
    setCrossOrigin(t) {
      return this.crossOrigin = t, this;
    }
    setWithCredentials(t) {
      return this.withCredentials = t, this;
    }
    setPath(t) {
      return this.path = t, this;
    }
    setResourcePath(t) {
      return this.resourcePath = t, this;
    }
    setRequestHeader(t) {
      return this.requestHeader = t, this;
    }
  };
  Ne.DEFAULT_MATERIAL_NAME = "__DEFAULT";
  var ps = new WeakMap;
  var Ic = new Ft;
  var Ld = new w;
  var Dd = new w;
  var Ud = new Ft;
  var js = new w;
  var Pc = new w;
  var Is = class extends Ss {
    constructor(t = -1, e = 1, n = 1, i = -1, r = 0.1, a = 2000) {
      super(), this.isOrthographicCamera = true, this.type = "OrthographicCamera", this.zoom = 1, this.view = null, this.left = t, this.right = e, this.top = n, this.bottom = i, this.near = r, this.far = a, this.updateProjectionMatrix();
    }
    copy(t, e) {
      return super.copy(t, e), this.left = t.left, this.right = t.right, this.top = t.top, this.bottom = t.bottom, this.near = t.near, this.far = t.far, this.zoom = t.zoom, this.view = t.view === null ? null : Object.assign({}, t.view), this;
    }
    setViewOffset(t, e, n, i, r, a) {
      this.view === null && (this.view = { enabled: true, fullWidth: 1, fullHeight: 1, offsetX: 0, offsetY: 0, width: 1, height: 1 }), this.view.enabled = true, this.view.fullWidth = t, this.view.fullHeight = e, this.view.offsetX = n, this.view.offsetY = i, this.view.width = r, this.view.height = a, this.updateProjectionMatrix();
    }
    clearViewOffset() {
      this.view !== null && (this.view.enabled = false), this.updateProjectionMatrix();
    }
    updateProjectionMatrix() {
      let t = (this.right - this.left) / (2 * this.zoom), e = (this.top - this.bottom) / (2 * this.zoom), n = (this.right + this.left) / 2, i = (this.top + this.bottom) / 2, r = n - t, a = n + t, o = i + e, l = i - e;
      if (this.view !== null && this.view.enabled) {
        let c = (this.right - this.left) / this.view.fullWidth / this.zoom, h = (this.top - this.bottom) / this.view.fullHeight / this.zoom;
        r += c * this.view.offsetX, a = r + c * this.view.width, o -= h * this.view.offsetY, l = o - h * this.view.height;
      }
      this.projectionMatrix.makeOrthographic(r, a, o, l, this.near, this.far, this.coordinateSystem), this.projectionMatrixInverse.copy(this.projectionMatrix).invert();
    }
    toJSON(t) {
      let e = super.toJSON(t);
      return e.object.zoom = this.zoom, e.object.left = this.left, e.object.right = this.right, e.object.top = this.top, e.object.bottom = this.bottom, e.object.near = this.near, e.object.far = this.far, this.view !== null && (e.object.view = Object.assign({}, this.view)), e;
    }
  };
  var Lc = new WeakMap;
  var Od = new Ft;
  var Bd = new Ft;
  var vi = new Ft;
  var jo = class extends Me {
    constructor(t = []) {
      super(), this.isArrayCamera = true, this.isMultiViewCamera = false, this.cameras = t;
    }
  };
  var yi = new w;
  var Dc = new Ue;
  var Kg = new w;
  var Mi = new w;
  var Si = new w;
  var bi = new w;
  var zd = new Ue;
  var Qg = new w;
  var Ei = new w;
  var nl = class {
    constructor(t, e, n) {
      this.binding = t, this.valueSize = n;
      let i, r, a;
      switch (e) {
        case "quaternion":
          i = this._slerp, r = this._slerpAdditive, a = this._setAdditiveIdentityQuaternion, this.buffer = new Float64Array(n * 6), this._workIndex = 5;
          break;
        case "string":
        case "bool":
          i = this._select, r = this._select, a = this._setAdditiveIdentityOther, this.buffer = new Array(n * 5);
          break;
        default:
          i = this._lerp, r = this._lerpAdditive, a = this._setAdditiveIdentityNumeric, this.buffer = new Float64Array(n * 5);
      }
      this._mixBufferRegion = i, this._mixBufferRegionAdditive = r, this._setIdentity = a, this._origIndex = 3, this._addIndex = 4, this.cumulativeWeight = 0, this.cumulativeWeightAdditive = 0, this.useCount = 0, this.referenceCount = 0;
    }
    accumulate(t, e) {
      let n = this.buffer, i = this.valueSize, r = t * i + i, a = this.cumulativeWeight;
      if (a === 0) {
        for (let o = 0;o !== i; ++o)
          n[r + o] = n[o];
        a = e;
      } else {
        a += e;
        let o = e / a;
        this._mixBufferRegion(n, r, 0, o, i);
      }
      this.cumulativeWeight = a;
    }
    accumulateAdditive(t) {
      let e = this.buffer, n = this.valueSize, i = n * this._addIndex;
      this.cumulativeWeightAdditive === 0 && this._setIdentity(), this._mixBufferRegionAdditive(e, i, 0, t, n), this.cumulativeWeightAdditive += t;
    }
    apply(t) {
      let e = this.valueSize, n = this.buffer, i = t * e + e, r = this.cumulativeWeight, a = this.cumulativeWeightAdditive, o = this.binding;
      if (this.cumulativeWeight = 0, this.cumulativeWeightAdditive = 0, r < 1) {
        let l = e * this._origIndex;
        this._mixBufferRegion(n, i, l, 1 - r, e);
      }
      a > 0 && this._mixBufferRegionAdditive(n, i, this._addIndex * e, 1, e);
      for (let l = e, c = e + e;l !== c; ++l)
        if (n[l] !== n[l + e]) {
          o.setValue(n, i);
          break;
        }
    }
    saveOriginalState() {
      let t = this.binding, e = this.buffer, n = this.valueSize, i = n * this._origIndex;
      t.getValue(e, i);
      for (let r = n, a = i;r !== a; ++r)
        e[r] = e[i + r % n];
      this._setIdentity(), this.cumulativeWeight = 0, this.cumulativeWeightAdditive = 0;
    }
    restoreOriginalState() {
      let t = this.valueSize * 3;
      this.binding.setValue(this.buffer, t);
    }
    _setAdditiveIdentityNumeric() {
      let t = this._addIndex * this.valueSize, e = t + this.valueSize;
      for (let n = t;n < e; n++)
        this.buffer[n] = 0;
    }
    _setAdditiveIdentityQuaternion() {
      this._setAdditiveIdentityNumeric(), this.buffer[this._addIndex * this.valueSize + 3] = 1;
    }
    _setAdditiveIdentityOther() {
      let t = this._origIndex * this.valueSize, e = this._addIndex * this.valueSize;
      for (let n = 0;n < this.valueSize; n++)
        this.buffer[e + n] = this.buffer[t + n];
    }
    _select(t, e, n, i, r) {
      if (i >= 0.5)
        for (let a = 0;a !== r; ++a)
          t[e + a] = t[n + a];
    }
    _slerp(t, e, n, i) {
      Ue.slerpFlat(t, e, t, e, t, n, i);
    }
    _slerpAdditive(t, e, n, i, r) {
      let a = this._workIndex * r;
      Ue.multiplyQuaternionsFlat(t, a, t, e, t, n), Ue.slerpFlat(t, e, t, e, t, a, i);
    }
    _lerp(t, e, n, i, r) {
      let a = 1 - i;
      for (let o = 0;o !== r; ++o) {
        let l = e + o;
        t[l] = t[l] * a + t[n + o] * i;
      }
    }
    _lerpAdditive(t, e, n, i, r) {
      for (let a = 0;a !== r; ++a) {
        let o = e + a;
        t[o] = t[o] + t[n + a] * i;
      }
    }
  };
  var vu = "\\[\\]\\.:\\/";
  var jg = new RegExp("[" + vu + "]", "g");
  var yu = "[^" + vu + "]";
  var t_ = "[^" + vu.replace("\\.", "") + "]";
  var e_ = /((?:WC+[\/:])*)/.source.replace("WC", yu);
  var n_ = /(WCOD+)?/.source.replace("WCOD", t_);
  var i_ = /(?:\.(WC+)(?:\[(.+)\])?)?/.source.replace("WC", yu);
  var s_ = /\.(WC+)(?:\[(.+)\])?/.source.replace("WC", yu);
  var r_ = new RegExp("^" + e_ + n_ + i_ + s_ + "$");
  var a_ = ["material", "materials", "bones", "map"];
  var Mh = class {
    constructor(t, e, n) {
      let i = n || re.parseTrackName(e);
      this._targetGroup = t, this._bindings = t.subscribe_(e, i);
    }
    getValue(t, e) {
      this.bind();
      let n = this._targetGroup.nCachedObjects_, i = this._bindings[n];
      i !== undefined && i.getValue(t, e);
    }
    setValue(t, e) {
      let n = this._bindings;
      for (let i = this._targetGroup.nCachedObjects_, r = n.length;i !== r; ++i)
        n[i].setValue(t, e);
    }
    bind() {
      let t = this._bindings;
      for (let e = this._targetGroup.nCachedObjects_, n = t.length;e !== n; ++e)
        t[e].bind();
    }
    unbind() {
      let t = this._bindings;
      for (let e = this._targetGroup.nCachedObjects_, n = t.length;e !== n; ++e)
        t[e].unbind();
    }
  };
  var re = class s33 {
    constructor(t, e, n) {
      this.path = e, this.parsedPath = n || s33.parseTrackName(e), this.node = s33.findNode(t, this.parsedPath.nodeName), this.rootNode = t, this.getValue = this._getValue_unbound, this.setValue = this._setValue_unbound;
    }
    static create(t, e, n) {
      return t && t.isAnimationObjectGroup ? new s33.Composite(t, e, n) : new s33(t, e, n);
    }
    static sanitizeNodeName(t) {
      return t.replace(/\s/g, "_").replace(jg, "");
    }
    static parseTrackName(t) {
      let e = r_.exec(t);
      if (e === null)
        throw new Error("PropertyBinding: Cannot parse trackName: " + t);
      let n = { nodeName: e[2], objectName: e[3], objectIndex: e[4], propertyName: e[5], propertyIndex: e[6] }, i = n.nodeName && n.nodeName.lastIndexOf(".");
      if (i !== undefined && i !== -1) {
        let r = n.nodeName.substring(i + 1);
        a_.indexOf(r) !== -1 && (n.nodeName = n.nodeName.substring(0, i), n.objectName = r);
      }
      if (n.propertyName === null || n.propertyName.length === 0)
        throw new Error("PropertyBinding: can not parse propertyName from trackName: " + t);
      return n;
    }
    static findNode(t, e) {
      if (e === undefined || e === "" || e === "." || e === -1 || e === t.name || e === t.uuid)
        return t;
      if (t.skeleton) {
        let n = t.skeleton.getBoneByName(e);
        if (n !== undefined)
          return n;
      }
      if (t.children) {
        let n = function(r) {
          for (let a = 0;a < r.length; a++) {
            let o = r[a];
            if (o.name === e || o.uuid === e)
              return o;
            let l = n(o.children);
            if (l)
              return l;
          }
          return null;
        }, i = n(t.children);
        if (i)
          return i;
      }
      return null;
    }
    _getValue_unavailable() {}
    _setValue_unavailable() {}
    _getValue_direct(t, e) {
      t[e] = this.targetObject[this.propertyName];
    }
    _getValue_array(t, e) {
      let n = this.resolvedProperty;
      for (let i = 0, r = n.length;i !== r; ++i)
        t[e++] = n[i];
    }
    _getValue_arrayElement(t, e) {
      t[e] = this.resolvedProperty[this.propertyIndex];
    }
    _getValue_toArray(t, e) {
      this.resolvedProperty.toArray(t, e);
    }
    _setValue_direct(t, e) {
      this.targetObject[this.propertyName] = t[e];
    }
    _setValue_direct_setNeedsUpdate(t, e) {
      this.targetObject[this.propertyName] = t[e], this.targetObject.needsUpdate = true;
    }
    _setValue_direct_setMatrixWorldNeedsUpdate(t, e) {
      this.targetObject[this.propertyName] = t[e], this.targetObject.matrixWorldNeedsUpdate = true;
    }
    _setValue_array(t, e) {
      let n = this.resolvedProperty;
      for (let i = 0, r = n.length;i !== r; ++i)
        n[i] = t[e++];
    }
    _setValue_array_setNeedsUpdate(t, e) {
      let n = this.resolvedProperty;
      for (let i = 0, r = n.length;i !== r; ++i)
        n[i] = t[e++];
      this.targetObject.needsUpdate = true;
    }
    _setValue_array_setMatrixWorldNeedsUpdate(t, e) {
      let n = this.resolvedProperty;
      for (let i = 0, r = n.length;i !== r; ++i)
        n[i] = t[e++];
      this.targetObject.matrixWorldNeedsUpdate = true;
    }
    _setValue_arrayElement(t, e) {
      this.resolvedProperty[this.propertyIndex] = t[e];
    }
    _setValue_arrayElement_setNeedsUpdate(t, e) {
      this.resolvedProperty[this.propertyIndex] = t[e], this.targetObject.needsUpdate = true;
    }
    _setValue_arrayElement_setMatrixWorldNeedsUpdate(t, e) {
      this.resolvedProperty[this.propertyIndex] = t[e], this.targetObject.matrixWorldNeedsUpdate = true;
    }
    _setValue_fromArray(t, e) {
      this.resolvedProperty.fromArray(t, e);
    }
    _setValue_fromArray_setNeedsUpdate(t, e) {
      this.resolvedProperty.fromArray(t, e), this.targetObject.needsUpdate = true;
    }
    _setValue_fromArray_setMatrixWorldNeedsUpdate(t, e) {
      this.resolvedProperty.fromArray(t, e), this.targetObject.matrixWorldNeedsUpdate = true;
    }
    _getValue_unbound(t, e) {
      this.bind(), this.getValue(t, e);
    }
    _setValue_unbound(t, e) {
      this.bind(), this.setValue(t, e);
    }
    bind() {
      let t = this.node, e = this.parsedPath, n = e.objectName, i = e.propertyName, r = e.propertyIndex;
      if (t || (t = s33.findNode(this.rootNode, e.nodeName), this.node = t), this.getValue = this._getValue_unavailable, this.setValue = this._setValue_unavailable, !t) {
        console.warn("THREE.PropertyBinding: No target node found for track: " + this.path + ".");
        return;
      }
      if (n) {
        let c = e.objectIndex;
        switch (n) {
          case "materials":
            if (!t.material) {
              console.error("THREE.PropertyBinding: Can not bind to material as node does not have a material.", this);
              return;
            }
            if (!t.material.materials) {
              console.error("THREE.PropertyBinding: Can not bind to material.materials as node.material does not have a materials array.", this);
              return;
            }
            t = t.material.materials;
            break;
          case "bones":
            if (!t.skeleton) {
              console.error("THREE.PropertyBinding: Can not bind to bones as node does not have a skeleton.", this);
              return;
            }
            t = t.skeleton.bones;
            for (let h = 0;h < t.length; h++)
              if (t[h].name === c) {
                c = h;
                break;
              }
            break;
          case "map":
            if ("map" in t) {
              t = t.map;
              break;
            }
            if (!t.material) {
              console.error("THREE.PropertyBinding: Can not bind to material as node does not have a material.", this);
              return;
            }
            if (!t.material.map) {
              console.error("THREE.PropertyBinding: Can not bind to material.map as node.material does not have a map.", this);
              return;
            }
            t = t.material.map;
            break;
          default:
            if (t[n] === undefined) {
              console.error("THREE.PropertyBinding: Can not bind to objectName of node undefined.", this);
              return;
            }
            t = t[n];
        }
        if (c !== undefined) {
          if (t[c] === undefined) {
            console.error("THREE.PropertyBinding: Trying to bind to objectIndex of objectName, but is undefined.", this, t);
            return;
          }
          t = t[c];
        }
      }
      let a = t[i];
      if (a === undefined) {
        let c = e.nodeName;
        console.error("THREE.PropertyBinding: Trying to update property for track: " + c + "." + i + " but it wasn't found.", t);
        return;
      }
      let o = this.Versioning.None;
      this.targetObject = t, t.isMaterial === true ? o = this.Versioning.NeedsUpdate : t.isObject3D === true && (o = this.Versioning.MatrixWorldNeedsUpdate);
      let l = this.BindingType.Direct;
      if (r !== undefined) {
        if (i === "morphTargetInfluences") {
          if (!t.geometry) {
            console.error("THREE.PropertyBinding: Can not bind to morphTargetInfluences because node does not have a geometry.", this);
            return;
          }
          if (!t.geometry.morphAttributes) {
            console.error("THREE.PropertyBinding: Can not bind to morphTargetInfluences because node does not have a geometry.morphAttributes.", this);
            return;
          }
          t.morphTargetDictionary[r] !== undefined && (r = t.morphTargetDictionary[r]);
        }
        l = this.BindingType.ArrayElement, this.resolvedProperty = a, this.propertyIndex = r;
      } else
        a.fromArray !== undefined && a.toArray !== undefined ? (l = this.BindingType.HasFromToArray, this.resolvedProperty = a) : Array.isArray(a) ? (l = this.BindingType.EntireArray, this.resolvedProperty = a) : this.propertyName = i;
      this.getValue = this.GetterByBindingType[l], this.setValue = this.SetterByBindingTypeAndVersioning[l][o];
    }
    unbind() {
      this.node = null, this.getValue = this._getValue_unbound, this.setValue = this._setValue_unbound;
    }
  };
  re.Composite = Mh;
  re.prototype.BindingType = { Direct: 0, EntireArray: 1, ArrayElement: 2, HasFromToArray: 3 };
  re.prototype.Versioning = { None: 0, NeedsUpdate: 1, MatrixWorldNeedsUpdate: 2 };
  re.prototype.GetterByBindingType = [re.prototype._getValue_direct, re.prototype._getValue_array, re.prototype._getValue_arrayElement, re.prototype._getValue_toArray];
  re.prototype.SetterByBindingTypeAndVersioning = [[re.prototype._setValue_direct, re.prototype._setValue_direct_setNeedsUpdate, re.prototype._setValue_direct_setMatrixWorldNeedsUpdate], [re.prototype._setValue_array, re.prototype._setValue_array_setNeedsUpdate, re.prototype._setValue_array_setMatrixWorldNeedsUpdate], [re.prototype._setValue_arrayElement, re.prototype._setValue_arrayElement_setNeedsUpdate, re.prototype._setValue_arrayElement_setMatrixWorldNeedsUpdate], [re.prototype._setValue_fromArray, re.prototype._setValue_fromArray_setNeedsUpdate, re.prototype._setValue_fromArray_setMatrixWorldNeedsUpdate]];
  var il = class {
    constructor(t, e, n = null, i = e.blendMode) {
      this._mixer = t, this._clip = e, this._localRoot = n, this.blendMode = i;
      let r = e.tracks, a = r.length, o = new Array(a), l = { endingStart: Ai, endingEnd: Ai };
      for (let c = 0;c !== a; ++c) {
        let h = r[c].createInterpolant(null);
        o[c] = h, h.settings = l;
      }
      this._interpolantSettings = l, this._interpolants = o, this._propertyBindings = new Array(a), this._cacheIndex = null, this._byClipCacheIndex = null, this._timeScaleInterpolant = null, this._weightInterpolant = null, this.loop = If, this._loopCount = -1, this._startTime = null, this.time = 0, this.timeScale = 1, this._effectiveTimeScale = 1, this.weight = 1, this._effectiveWeight = 1, this.repetitions = 1 / 0, this.paused = false, this.enabled = true, this.clampWhenFinished = false, this.zeroSlopeAtStart = true, this.zeroSlopeAtEnd = true;
    }
    play() {
      return this._mixer._activateAction(this), this;
    }
    stop() {
      return this._mixer._deactivateAction(this), this.reset();
    }
    reset() {
      return this.paused = false, this.enabled = true, this.time = 0, this._loopCount = -1, this._startTime = null, this.stopFading().stopWarping();
    }
    isRunning() {
      return this.enabled && !this.paused && this.timeScale !== 0 && this._startTime === null && this._mixer._isActiveAction(this);
    }
    isScheduled() {
      return this._mixer._isActiveAction(this);
    }
    startAt(t) {
      return this._startTime = t, this;
    }
    setLoop(t, e) {
      return this.loop = t, this.repetitions = e, this;
    }
    setEffectiveWeight(t) {
      return this.weight = t, this._effectiveWeight = this.enabled ? t : 0, this.stopFading();
    }
    getEffectiveWeight() {
      return this._effectiveWeight;
    }
    fadeIn(t) {
      return this._scheduleFading(t, 0, 1);
    }
    fadeOut(t) {
      return this._scheduleFading(t, 1, 0);
    }
    crossFadeFrom(t, e, n = false) {
      if (t.fadeOut(e), this.fadeIn(e), n === true) {
        let i = this._clip.duration, r = t._clip.duration, a = r / i, o = i / r;
        t.warp(1, a, e), this.warp(o, 1, e);
      }
      return this;
    }
    crossFadeTo(t, e, n = false) {
      return t.crossFadeFrom(this, e, n);
    }
    stopFading() {
      let t = this._weightInterpolant;
      return t !== null && (this._weightInterpolant = null, this._mixer._takeBackControlInterpolant(t)), this;
    }
    setEffectiveTimeScale(t) {
      return this.timeScale = t, this._effectiveTimeScale = this.paused ? 0 : t, this.stopWarping();
    }
    getEffectiveTimeScale() {
      return this._effectiveTimeScale;
    }
    setDuration(t) {
      return this.timeScale = this._clip.duration / t, this.stopWarping();
    }
    syncWith(t) {
      return this.time = t.time, this.timeScale = t.timeScale, this.stopWarping();
    }
    halt(t) {
      return this.warp(this._effectiveTimeScale, 0, t);
    }
    warp(t, e, n) {
      let i = this._mixer, r = i.time, a = this.timeScale, o = this._timeScaleInterpolant;
      o === null && (o = i._lendControlInterpolant(), this._timeScaleInterpolant = o);
      let { parameterPositions: l, sampleValues: c } = o;
      return l[0] = r, l[1] = r + n, c[0] = t / a, c[1] = e / a, this;
    }
    stopWarping() {
      let t = this._timeScaleInterpolant;
      return t !== null && (this._timeScaleInterpolant = null, this._mixer._takeBackControlInterpolant(t)), this;
    }
    getMixer() {
      return this._mixer;
    }
    getClip() {
      return this._clip;
    }
    getRoot() {
      return this._localRoot || this._mixer._root;
    }
    _update(t, e, n, i) {
      if (!this.enabled) {
        this._updateWeight(t);
        return;
      }
      let r = this._startTime;
      if (r !== null) {
        let l = (t - r) * n;
        l < 0 || n === 0 ? e = 0 : (this._startTime = null, e = n * l);
      }
      e *= this._updateTimeScale(t);
      let a = this._updateTime(e), o = this._updateWeight(t);
      if (o > 0) {
        let l = this._interpolants, c = this._propertyBindings;
        switch (this.blendMode) {
          case uu:
            for (let h = 0, u = l.length;h !== u; ++h)
              l[h].evaluate(a), c[h].accumulateAdditive(o);
            break;
          case Wl:
          default:
            for (let h = 0, u = l.length;h !== u; ++h)
              l[h].evaluate(a), c[h].accumulate(i, o);
        }
      }
    }
    _updateWeight(t) {
      let e = 0;
      if (this.enabled) {
        e = this.weight;
        let n = this._weightInterpolant;
        if (n !== null) {
          let i = n.evaluate(t)[0];
          e *= i, t > n.parameterPositions[1] && (this.stopFading(), i === 0 && (this.enabled = false));
        }
      }
      return this._effectiveWeight = e, e;
    }
    _updateTimeScale(t) {
      let e = 0;
      if (!this.paused) {
        e = this.timeScale;
        let n = this._timeScaleInterpolant;
        if (n !== null) {
          let i = n.evaluate(t)[0];
          e *= i, t > n.parameterPositions[1] && (this.stopWarping(), e === 0 ? this.paused = true : this.timeScale = e);
        }
      }
      return this._effectiveTimeScale = e, e;
    }
    _updateTime(t) {
      let e = this._clip.duration, n = this.loop, i = this.time + t, r = this._loopCount, a = n === Pf;
      if (t === 0)
        return r === -1 ? i : a && (r & 1) === 1 ? e - i : i;
      if (n === Rf) {
        r === -1 && (this._loopCount = 0, this._setEndings(true, true, false));
        t: {
          if (i >= e)
            i = e;
          else if (i < 0)
            i = 0;
          else {
            this.time = i;
            break t;
          }
          this.clampWhenFinished ? this.paused = true : this.enabled = false, this.time = i, this._mixer.dispatchEvent({ type: "finished", action: this, direction: t < 0 ? -1 : 1 });
        }
      } else {
        if (r === -1 && (t >= 0 ? (r = 0, this._setEndings(true, this.repetitions === 0, a)) : this._setEndings(this.repetitions === 0, true, a)), i >= e || i < 0) {
          let o = Math.floor(i / e);
          i -= e * o, r += Math.abs(o);
          let l = this.repetitions - r;
          if (l <= 0)
            this.clampWhenFinished ? this.paused = true : this.enabled = false, i = t > 0 ? e : 0, this.time = i, this._mixer.dispatchEvent({ type: "finished", action: this, direction: t > 0 ? 1 : -1 });
          else {
            if (l === 1) {
              let c = t < 0;
              this._setEndings(c, !c, a);
            } else
              this._setEndings(false, false, a);
            this._loopCount = r, this.time = i, this._mixer.dispatchEvent({ type: "loop", action: this, loopDelta: o });
          }
        } else
          this.time = i;
        if (a && (r & 1) === 1)
          return e - i;
      }
      return i;
    }
    _setEndings(t, e, n) {
      let i = this._interpolantSettings;
      n ? (i.endingStart = wi, i.endingEnd = wi) : (t ? i.endingStart = this.zeroSlopeAtStart ? wi : Ai : i.endingStart = lr, e ? i.endingEnd = this.zeroSlopeAtEnd ? wi : Ai : i.endingEnd = lr);
    }
    _scheduleFading(t, e, n) {
      let i = this._mixer, r = i.time, a = this._weightInterpolant;
      a === null && (a = i._lendControlInterpolant(), this._weightInterpolant = a);
      let { parameterPositions: o, sampleValues: l } = a;
      return o[0] = r, l[0] = e, o[1] = r + t, l[1] = n, this;
    }
  };
  var o_ = new Float32Array(1);
  var bh = class extends cn {
    constructor(t) {
      super(), this._root = t, this._initMemoryManager(), this._accuIndex = 0, this.time = 0, this.timeScale = 1;
    }
    _bindAction(t, e) {
      let n = t._localRoot || this._root, i = t._clip.tracks, r = i.length, a = t._propertyBindings, o = t._interpolants, l = n.uuid, c = this._bindingsByRootAndName, h = c[l];
      h === undefined && (h = {}, c[l] = h);
      for (let u = 0;u !== r; ++u) {
        let d = i[u], f = d.name, m = h[f];
        if (m !== undefined)
          ++m.referenceCount, a[u] = m;
        else {
          if (m = a[u], m !== undefined) {
            m._cacheIndex === null && (++m.referenceCount, this._addInactiveBinding(m, l, f));
            continue;
          }
          let _ = e && e._propertyBindings[u].binding.parsedPath;
          m = new nl(re.create(n, f, _), d.ValueTypeName, d.getValueSize()), ++m.referenceCount, this._addInactiveBinding(m, l, f), a[u] = m;
        }
        o[u].resultBuffer = m.buffer;
      }
    }
    _activateAction(t) {
      if (!this._isActiveAction(t)) {
        if (t._cacheIndex === null) {
          let n = (t._localRoot || this._root).uuid, i = t._clip.uuid, r = this._actionsByClip[i];
          this._bindAction(t, r && r.knownActions[0]), this._addInactiveAction(t, i, n);
        }
        let e = t._propertyBindings;
        for (let n = 0, i = e.length;n !== i; ++n) {
          let r = e[n];
          r.useCount++ === 0 && (this._lendBinding(r), r.saveOriginalState());
        }
        this._lendAction(t);
      }
    }
    _deactivateAction(t) {
      if (this._isActiveAction(t)) {
        let e = t._propertyBindings;
        for (let n = 0, i = e.length;n !== i; ++n) {
          let r = e[n];
          --r.useCount === 0 && (r.restoreOriginalState(), this._takeBackBinding(r));
        }
        this._takeBackAction(t);
      }
    }
    _initMemoryManager() {
      this._actions = [], this._nActiveActions = 0, this._actionsByClip = {}, this._bindings = [], this._nActiveBindings = 0, this._bindingsByRootAndName = {}, this._controlInterpolants = [], this._nActiveControlInterpolants = 0;
      let t = this;
      this.stats = { actions: { get total() {
        return t._actions.length;
      }, get inUse() {
        return t._nActiveActions;
      } }, bindings: { get total() {
        return t._bindings.length;
      }, get inUse() {
        return t._nActiveBindings;
      } }, controlInterpolants: { get total() {
        return t._controlInterpolants.length;
      }, get inUse() {
        return t._nActiveControlInterpolants;
      } } };
    }
    _isActiveAction(t) {
      let e = t._cacheIndex;
      return e !== null && e < this._nActiveActions;
    }
    _addInactiveAction(t, e, n) {
      let i = this._actions, r = this._actionsByClip, a = r[e];
      if (a === undefined)
        a = { knownActions: [t], actionByRoot: {} }, t._byClipCacheIndex = 0, r[e] = a;
      else {
        let o = a.knownActions;
        t._byClipCacheIndex = o.length, o.push(t);
      }
      t._cacheIndex = i.length, i.push(t), a.actionByRoot[n] = t;
    }
    _removeInactiveAction(t) {
      let e = this._actions, n = e[e.length - 1], i = t._cacheIndex;
      n._cacheIndex = i, e[i] = n, e.pop(), t._cacheIndex = null;
      let r = t._clip.uuid, a = this._actionsByClip, o = a[r], l = o.knownActions, c = l[l.length - 1], h = t._byClipCacheIndex;
      c._byClipCacheIndex = h, l[h] = c, l.pop(), t._byClipCacheIndex = null;
      let u = o.actionByRoot, d = (t._localRoot || this._root).uuid;
      delete u[d], l.length === 0 && delete a[r], this._removeInactiveBindingsForAction(t);
    }
    _removeInactiveBindingsForAction(t) {
      let e = t._propertyBindings;
      for (let n = 0, i = e.length;n !== i; ++n) {
        let r = e[n];
        --r.referenceCount === 0 && this._removeInactiveBinding(r);
      }
    }
    _lendAction(t) {
      let e = this._actions, n = t._cacheIndex, i = this._nActiveActions++, r = e[i];
      t._cacheIndex = i, e[i] = t, r._cacheIndex = n, e[n] = r;
    }
    _takeBackAction(t) {
      let e = this._actions, n = t._cacheIndex, i = --this._nActiveActions, r = e[i];
      t._cacheIndex = i, e[i] = t, r._cacheIndex = n, e[n] = r;
    }
    _addInactiveBinding(t, e, n) {
      let i = this._bindingsByRootAndName, r = this._bindings, a = i[e];
      a === undefined && (a = {}, i[e] = a), a[n] = t, t._cacheIndex = r.length, r.push(t);
    }
    _removeInactiveBinding(t) {
      let e = this._bindings, n = t.binding, i = n.rootNode.uuid, r = n.path, a = this._bindingsByRootAndName, o = a[i], l = e[e.length - 1], c = t._cacheIndex;
      l._cacheIndex = c, e[c] = l, e.pop(), delete o[r], Object.keys(o).length === 0 && delete a[i];
    }
    _lendBinding(t) {
      let e = this._bindings, n = t._cacheIndex, i = this._nActiveBindings++, r = e[i];
      t._cacheIndex = i, e[i] = t, r._cacheIndex = n, e[n] = r;
    }
    _takeBackBinding(t) {
      let e = this._bindings, n = t._cacheIndex, i = --this._nActiveBindings, r = e[i];
      t._cacheIndex = i, e[i] = t, r._cacheIndex = n, e[n] = r;
    }
    _lendControlInterpolant() {
      let t = this._controlInterpolants, e = this._nActiveControlInterpolants++, n = t[e];
      return n === undefined && (n = new Ur(new Float32Array(2), new Float32Array(2), 1, o_), n.__cacheIndex = e, t[e] = n), n;
    }
    _takeBackControlInterpolant(t) {
      let e = this._controlInterpolants, n = t.__cacheIndex, i = --this._nActiveControlInterpolants, r = e[i];
      t.__cacheIndex = i, e[i] = t, r.__cacheIndex = n, e[n] = r;
    }
    clipAction(t, e, n) {
      let i = e || this._root, r = i.uuid, a = typeof t == "string" ? Gi.findByName(i, t) : t, o = a !== null ? a.uuid : t, l = this._actionsByClip[o], c = null;
      if (n === undefined && (a !== null ? n = a.blendMode : n = Wl), l !== undefined) {
        let u = l.actionByRoot[r];
        if (u !== undefined && u.blendMode === n)
          return u;
        c = l.knownActions[0], a === null && (a = c._clip);
      }
      if (a === null)
        return null;
      let h = new il(this, a, e, n);
      return this._bindAction(h, c), this._addInactiveAction(h, o, r), h;
    }
    existingAction(t, e) {
      let n = e || this._root, i = n.uuid, r = typeof t == "string" ? Gi.findByName(n, t) : t, a = r ? r.uuid : t, o = this._actionsByClip[a];
      return o !== undefined && o.actionByRoot[i] || null;
    }
    stopAllAction() {
      let t = this._actions, e = this._nActiveActions;
      for (let n = e - 1;n >= 0; --n)
        t[n].stop();
      return this;
    }
    update(t) {
      t *= this.timeScale;
      let e = this._actions, n = this._nActiveActions, i = this.time += t, r = Math.sign(t), a = this._accuIndex ^= 1;
      for (let c = 0;c !== n; ++c)
        e[c]._update(i, t, r, a);
      let o = this._bindings, l = this._nActiveBindings;
      for (let c = 0;c !== l; ++c)
        o[c].apply(a);
      return this;
    }
    setTime(t) {
      this.time = 0;
      for (let e = 0;e < this._actions.length; e++)
        this._actions[e].time = 0;
      return this.update(t);
    }
    getRoot() {
      return this._root;
    }
    uncacheClip(t) {
      let e = this._actions, n = t.uuid, i = this._actionsByClip, r = i[n];
      if (r !== undefined) {
        let a = r.knownActions;
        for (let o = 0, l = a.length;o !== l; ++o) {
          let c = a[o];
          this._deactivateAction(c);
          let h = c._cacheIndex, u = e[e.length - 1];
          c._cacheIndex = null, c._byClipCacheIndex = null, u._cacheIndex = h, e[h] = u, e.pop(), this._removeInactiveBindingsForAction(c);
        }
        delete i[n];
      }
    }
    uncacheRoot(t) {
      let e = t.uuid, n = this._actionsByClip;
      for (let a in n) {
        let o = n[a].actionByRoot, l = o[e];
        l !== undefined && (this._deactivateAction(l), this._removeInactiveAction(l));
      }
      let i = this._bindingsByRootAndName, r = i[e];
      if (r !== undefined)
        for (let a in r) {
          let o = r[a];
          o.restoreOriginalState(), this._removeInactiveBinding(o);
        }
    }
    uncacheAction(t, e) {
      let n = this.existingAction(t, e);
      n !== null && (this._deactivateAction(n), this._removeInactiveAction(n));
    }
  };
  var kd = new Ft;
  var Hd = new $;
  var Gd = new w;
  var Na = new w;
  var Wd = new w;
  var ni = new w;
  var Fa = new Ft;
  var Uc = new Ft;
  var c_ = new w;
  var Xd = new mt;
  var qd = new mt;
  var Yd = new w;
  var Oa = new w;
  var Zd = new w;
  var Ba = new w;
  var ge = new Ss;
  var za = new we;
  var Jd = new w;
  function Xl(s34, t, e, n) {
    let i = f_(n);
    switch (e) {
      case ou:
        return s34 * t;
      case ml:
        return s34 * t / i.components * i.byteLength;
      case Wr:
        return s34 * t / i.components * i.byteLength;
      case cu:
        return s34 * t * 2 / i.components * i.byteLength;
      case gl:
        return s34 * t * 2 / i.components * i.byteLength;
      case lu:
        return s34 * t * 3 / i.components * i.byteLength;
      case ke:
        return s34 * t * 4 / i.components * i.byteLength;
      case _l:
        return s34 * t * 4 / i.components * i.byteLength;
      case Xr:
      case qr:
        return Math.floor((s34 + 3) / 4) * Math.floor((t + 3) / 4) * 8;
      case Yr:
      case Zr:
        return Math.floor((s34 + 3) / 4) * Math.floor((t + 3) / 4) * 16;
      case vl:
      case Ml:
        return Math.max(s34, 16) * Math.max(t, 8) / 4;
      case xl:
      case yl:
        return Math.max(s34, 8) * Math.max(t, 8) / 2;
      case Sl:
      case bl:
        return Math.floor((s34 + 3) / 4) * Math.floor((t + 3) / 4) * 8;
      case El:
        return Math.floor((s34 + 3) / 4) * Math.floor((t + 3) / 4) * 16;
      case Tl:
        return Math.floor((s34 + 3) / 4) * Math.floor((t + 3) / 4) * 16;
      case Al:
        return Math.floor((s34 + 4) / 5) * Math.floor((t + 3) / 4) * 16;
      case wl:
        return Math.floor((s34 + 4) / 5) * Math.floor((t + 4) / 5) * 16;
      case Cl:
        return Math.floor((s34 + 5) / 6) * Math.floor((t + 4) / 5) * 16;
      case Rl:
        return Math.floor((s34 + 5) / 6) * Math.floor((t + 5) / 6) * 16;
      case Il:
        return Math.floor((s34 + 7) / 8) * Math.floor((t + 4) / 5) * 16;
      case Pl:
        return Math.floor((s34 + 7) / 8) * Math.floor((t + 5) / 6) * 16;
      case Ll:
        return Math.floor((s34 + 7) / 8) * Math.floor((t + 7) / 8) * 16;
      case Dl:
        return Math.floor((s34 + 9) / 10) * Math.floor((t + 4) / 5) * 16;
      case Ul:
        return Math.floor((s34 + 9) / 10) * Math.floor((t + 5) / 6) * 16;
      case Nl:
        return Math.floor((s34 + 9) / 10) * Math.floor((t + 7) / 8) * 16;
      case Fl:
        return Math.floor((s34 + 9) / 10) * Math.floor((t + 9) / 10) * 16;
      case Ol:
        return Math.floor((s34 + 11) / 12) * Math.floor((t + 9) / 10) * 16;
      case Bl:
        return Math.floor((s34 + 11) / 12) * Math.floor((t + 11) / 12) * 16;
      case Jr:
      case zl:
      case kl:
        return Math.ceil(s34 / 4) * Math.ceil(t / 4) * 16;
      case hu:
      case Vl:
        return Math.ceil(s34 / 4) * Math.ceil(t / 4) * 8;
      case Hl:
      case Gl:
        return Math.ceil(s34 / 4) * Math.ceil(t / 4) * 16;
    }
    throw new Error(`Unable to determine texture byte length for ${e} format.`);
  }
  function f_(s34) {
    switch (s34) {
      case xn:
      case su:
        return { byteLength: 1, components: 1 };
      case Ds:
      case ru:
      case Us:
        return { byteLength: 2, components: 1 };
      case fl:
      case pl:
        return { byteLength: 2, components: 4 };
      case Zn:
      case dl:
      case qe:
        return { byteLength: 4, components: 1 };
      case au:
        return { byteLength: 4, components: 3 };
    }
    throw new Error(`Unknown texture type ${s34}.`);
  }
  typeof __THREE_DEVTOOLS__ < "u" && __THREE_DEVTOOLS__.dispatchEvent(new CustomEvent("register", { detail: { revision: "178" } }));
  typeof window < "u" && (window.__THREE__ ? console.warn("WARNING: Multiple instances of Three.js being imported.") : window.__THREE__ = "178");
  function wp() {
    let s34 = null, t = false, e = null, n = null;
    function i(r, a) {
      e(r, a), n = s34.requestAnimationFrame(i);
    }
    return { start: function() {
      t !== true && e !== null && (n = s34.requestAnimationFrame(i), t = true);
    }, stop: function() {
      s34.cancelAnimationFrame(n), t = false;
    }, setAnimationLoop: function(r) {
      e = r;
    }, setContext: function(r) {
      s34 = r;
    } };
  }
  function p_(s34) {
    let t = new WeakMap;
    function e(o, l) {
      let { array: c, usage: h } = o, u = c.byteLength, d = s34.createBuffer();
      s34.bindBuffer(l, d), s34.bufferData(l, c, h), o.onUploadCallback();
      let f;
      if (c instanceof Float32Array)
        f = s34.FLOAT;
      else if (typeof Float16Array < "u" && c instanceof Float16Array)
        f = s34.HALF_FLOAT;
      else if (c instanceof Uint16Array)
        o.isFloat16BufferAttribute ? f = s34.HALF_FLOAT : f = s34.UNSIGNED_SHORT;
      else if (c instanceof Int16Array)
        f = s34.SHORT;
      else if (c instanceof Uint32Array)
        f = s34.UNSIGNED_INT;
      else if (c instanceof Int32Array)
        f = s34.INT;
      else if (c instanceof Int8Array)
        f = s34.BYTE;
      else if (c instanceof Uint8Array)
        f = s34.UNSIGNED_BYTE;
      else if (c instanceof Uint8ClampedArray)
        f = s34.UNSIGNED_BYTE;
      else
        throw new Error("THREE.WebGLAttributes: Unsupported buffer data format: " + c);
      return { buffer: d, type: f, bytesPerElement: c.BYTES_PER_ELEMENT, version: o.version, size: u };
    }
    function n(o, l, c) {
      let { array: h, updateRanges: u } = l;
      if (s34.bindBuffer(c, o), u.length === 0)
        s34.bufferSubData(c, 0, h);
      else {
        u.sort((f, m) => f.start - m.start);
        let d = 0;
        for (let f = 1;f < u.length; f++) {
          let m = u[d], _ = u[f];
          _.start <= m.start + m.count + 1 ? m.count = Math.max(m.count, _.start + _.count - m.start) : (++d, u[d] = _);
        }
        u.length = d + 1;
        for (let f = 0, m = u.length;f < m; f++) {
          let _ = u[f];
          s34.bufferSubData(c, _.start * h.BYTES_PER_ELEMENT, h, _.start, _.count);
        }
        l.clearUpdateRanges();
      }
      l.onUploadCallback();
    }
    function i(o) {
      return o.isInterleavedBufferAttribute && (o = o.data), t.get(o);
    }
    function r(o) {
      o.isInterleavedBufferAttribute && (o = o.data);
      let l = t.get(o);
      l && (s34.deleteBuffer(l.buffer), t.delete(o));
    }
    function a(o, l) {
      if (o.isInterleavedBufferAttribute && (o = o.data), o.isGLBufferAttribute) {
        let h = t.get(o);
        (!h || h.version < o.version) && t.set(o, { buffer: o.buffer, type: o.type, bytesPerElement: o.elementSize, version: o.version });
        return;
      }
      let c = t.get(o);
      if (c === undefined)
        t.set(o, e(o, l));
      else if (c.version < o.version) {
        if (c.size !== o.array.byteLength)
          throw new Error("THREE.WebGLAttributes: The size of the buffer attribute's array buffer does not match the original size. Resizing buffer attributes is not supported.");
        n(c.buffer, o, l), c.version = o.version;
      }
    }
    return { get: i, remove: r, update: a };
  }
  var m_ = `#ifdef USE_ALPHAHASH
	if ( diffuseColor.a < getAlphaHashThreshold( vPosition ) ) discard;
#endif`;
  var g_ = `#ifdef USE_ALPHAHASH
	const float ALPHA_HASH_SCALE = 0.05;
	float hash2D( vec2 value ) {
		return fract( 1.0e4 * sin( 17.0 * value.x + 0.1 * value.y ) * ( 0.1 + abs( sin( 13.0 * value.y + value.x ) ) ) );
	}
	float hash3D( vec3 value ) {
		return hash2D( vec2( hash2D( value.xy ), value.z ) );
	}
	float getAlphaHashThreshold( vec3 position ) {
		float maxDeriv = max(
			length( dFdx( position.xyz ) ),
			length( dFdy( position.xyz ) )
		);
		float pixScale = 1.0 / ( ALPHA_HASH_SCALE * maxDeriv );
		vec2 pixScales = vec2(
			exp2( floor( log2( pixScale ) ) ),
			exp2( ceil( log2( pixScale ) ) )
		);
		vec2 alpha = vec2(
			hash3D( floor( pixScales.x * position.xyz ) ),
			hash3D( floor( pixScales.y * position.xyz ) )
		);
		float lerpFactor = fract( log2( pixScale ) );
		float x = ( 1.0 - lerpFactor ) * alpha.x + lerpFactor * alpha.y;
		float a = min( lerpFactor, 1.0 - lerpFactor );
		vec3 cases = vec3(
			x * x / ( 2.0 * a * ( 1.0 - a ) ),
			( x - 0.5 * a ) / ( 1.0 - a ),
			1.0 - ( ( 1.0 - x ) * ( 1.0 - x ) / ( 2.0 * a * ( 1.0 - a ) ) )
		);
		float threshold = ( x < ( 1.0 - a ) )
			? ( ( x < a ) ? cases.x : cases.y )
			: cases.z;
		return clamp( threshold , 1.0e-6, 1.0 );
	}
#endif`;
  var __ = `#ifdef USE_ALPHAMAP
	diffuseColor.a *= texture2D( alphaMap, vAlphaMapUv ).g;
#endif`;
  var x_ = `#ifdef USE_ALPHAMAP
	uniform sampler2D alphaMap;
#endif`;
  var v_ = `#ifdef USE_ALPHATEST
	#ifdef ALPHA_TO_COVERAGE
	diffuseColor.a = smoothstep( alphaTest, alphaTest + fwidth( diffuseColor.a ), diffuseColor.a );
	if ( diffuseColor.a == 0.0 ) discard;
	#else
	if ( diffuseColor.a < alphaTest ) discard;
	#endif
#endif`;
  var y_ = `#ifdef USE_ALPHATEST
	uniform float alphaTest;
#endif`;
  var M_ = `#ifdef USE_AOMAP
	float ambientOcclusion = ( texture2D( aoMap, vAoMapUv ).r - 1.0 ) * aoMapIntensity + 1.0;
	reflectedLight.indirectDiffuse *= ambientOcclusion;
	#if defined( USE_CLEARCOAT ) 
		clearcoatSpecularIndirect *= ambientOcclusion;
	#endif
	#if defined( USE_SHEEN ) 
		sheenSpecularIndirect *= ambientOcclusion;
	#endif
	#if defined( USE_ENVMAP ) && defined( STANDARD )
		float dotNV = saturate( dot( geometryNormal, geometryViewDir ) );
		reflectedLight.indirectSpecular *= computeSpecularOcclusion( dotNV, ambientOcclusion, material.roughness );
	#endif
#endif`;
  var S_ = `#ifdef USE_AOMAP
	uniform sampler2D aoMap;
	uniform float aoMapIntensity;
#endif`;
  var b_ = `#ifdef USE_BATCHING
	#if ! defined( GL_ANGLE_multi_draw )
	#define gl_DrawID _gl_DrawID
	uniform int _gl_DrawID;
	#endif
	uniform highp sampler2D batchingTexture;
	uniform highp usampler2D batchingIdTexture;
	mat4 getBatchingMatrix( const in float i ) {
		int size = textureSize( batchingTexture, 0 ).x;
		int j = int( i ) * 4;
		int x = j % size;
		int y = j / size;
		vec4 v1 = texelFetch( batchingTexture, ivec2( x, y ), 0 );
		vec4 v2 = texelFetch( batchingTexture, ivec2( x + 1, y ), 0 );
		vec4 v3 = texelFetch( batchingTexture, ivec2( x + 2, y ), 0 );
		vec4 v4 = texelFetch( batchingTexture, ivec2( x + 3, y ), 0 );
		return mat4( v1, v2, v3, v4 );
	}
	float getIndirectIndex( const in int i ) {
		int size = textureSize( batchingIdTexture, 0 ).x;
		int x = i % size;
		int y = i / size;
		return float( texelFetch( batchingIdTexture, ivec2( x, y ), 0 ).r );
	}
#endif
#ifdef USE_BATCHING_COLOR
	uniform sampler2D batchingColorTexture;
	vec3 getBatchingColor( const in float i ) {
		int size = textureSize( batchingColorTexture, 0 ).x;
		int j = int( i );
		int x = j % size;
		int y = j / size;
		return texelFetch( batchingColorTexture, ivec2( x, y ), 0 ).rgb;
	}
#endif`;
  var E_ = `#ifdef USE_BATCHING
	mat4 batchingMatrix = getBatchingMatrix( getIndirectIndex( gl_DrawID ) );
#endif`;
  var T_ = `vec3 transformed = vec3( position );
#ifdef USE_ALPHAHASH
	vPosition = vec3( position );
#endif`;
  var A_ = `vec3 objectNormal = vec3( normal );
#ifdef USE_TANGENT
	vec3 objectTangent = vec3( tangent.xyz );
#endif`;
  var w_ = `float G_BlinnPhong_Implicit( ) {
	return 0.25;
}
float D_BlinnPhong( const in float shininess, const in float dotNH ) {
	return RECIPROCAL_PI * ( shininess * 0.5 + 1.0 ) * pow( dotNH, shininess );
}
vec3 BRDF_BlinnPhong( const in vec3 lightDir, const in vec3 viewDir, const in vec3 normal, const in vec3 specularColor, const in float shininess ) {
	vec3 halfDir = normalize( lightDir + viewDir );
	float dotNH = saturate( dot( normal, halfDir ) );
	float dotVH = saturate( dot( viewDir, halfDir ) );
	vec3 F = F_Schlick( specularColor, 1.0, dotVH );
	float G = G_BlinnPhong_Implicit( );
	float D = D_BlinnPhong( shininess, dotNH );
	return F * ( G * D );
} // validated`;
  var C_ = `#ifdef USE_IRIDESCENCE
	const mat3 XYZ_TO_REC709 = mat3(
		 3.2404542, -0.9692660,  0.0556434,
		-1.5371385,  1.8760108, -0.2040259,
		-0.4985314,  0.0415560,  1.0572252
	);
	vec3 Fresnel0ToIor( vec3 fresnel0 ) {
		vec3 sqrtF0 = sqrt( fresnel0 );
		return ( vec3( 1.0 ) + sqrtF0 ) / ( vec3( 1.0 ) - sqrtF0 );
	}
	vec3 IorToFresnel0( vec3 transmittedIor, float incidentIor ) {
		return pow2( ( transmittedIor - vec3( incidentIor ) ) / ( transmittedIor + vec3( incidentIor ) ) );
	}
	float IorToFresnel0( float transmittedIor, float incidentIor ) {
		return pow2( ( transmittedIor - incidentIor ) / ( transmittedIor + incidentIor ));
	}
	vec3 evalSensitivity( float OPD, vec3 shift ) {
		float phase = 2.0 * PI * OPD * 1.0e-9;
		vec3 val = vec3( 5.4856e-13, 4.4201e-13, 5.2481e-13 );
		vec3 pos = vec3( 1.6810e+06, 1.7953e+06, 2.2084e+06 );
		vec3 var = vec3( 4.3278e+09, 9.3046e+09, 6.6121e+09 );
		vec3 xyz = val * sqrt( 2.0 * PI * var ) * cos( pos * phase + shift ) * exp( - pow2( phase ) * var );
		xyz.x += 9.7470e-14 * sqrt( 2.0 * PI * 4.5282e+09 ) * cos( 2.2399e+06 * phase + shift[ 0 ] ) * exp( - 4.5282e+09 * pow2( phase ) );
		xyz /= 1.0685e-7;
		vec3 rgb = XYZ_TO_REC709 * xyz;
		return rgb;
	}
	vec3 evalIridescence( float outsideIOR, float eta2, float cosTheta1, float thinFilmThickness, vec3 baseF0 ) {
		vec3 I;
		float iridescenceIOR = mix( outsideIOR, eta2, smoothstep( 0.0, 0.03, thinFilmThickness ) );
		float sinTheta2Sq = pow2( outsideIOR / iridescenceIOR ) * ( 1.0 - pow2( cosTheta1 ) );
		float cosTheta2Sq = 1.0 - sinTheta2Sq;
		if ( cosTheta2Sq < 0.0 ) {
			return vec3( 1.0 );
		}
		float cosTheta2 = sqrt( cosTheta2Sq );
		float R0 = IorToFresnel0( iridescenceIOR, outsideIOR );
		float R12 = F_Schlick( R0, 1.0, cosTheta1 );
		float T121 = 1.0 - R12;
		float phi12 = 0.0;
		if ( iridescenceIOR < outsideIOR ) phi12 = PI;
		float phi21 = PI - phi12;
		vec3 baseIOR = Fresnel0ToIor( clamp( baseF0, 0.0, 0.9999 ) );		vec3 R1 = IorToFresnel0( baseIOR, iridescenceIOR );
		vec3 R23 = F_Schlick( R1, 1.0, cosTheta2 );
		vec3 phi23 = vec3( 0.0 );
		if ( baseIOR[ 0 ] < iridescenceIOR ) phi23[ 0 ] = PI;
		if ( baseIOR[ 1 ] < iridescenceIOR ) phi23[ 1 ] = PI;
		if ( baseIOR[ 2 ] < iridescenceIOR ) phi23[ 2 ] = PI;
		float OPD = 2.0 * iridescenceIOR * thinFilmThickness * cosTheta2;
		vec3 phi = vec3( phi21 ) + phi23;
		vec3 R123 = clamp( R12 * R23, 1e-5, 0.9999 );
		vec3 r123 = sqrt( R123 );
		vec3 Rs = pow2( T121 ) * R23 / ( vec3( 1.0 ) - R123 );
		vec3 C0 = R12 + Rs;
		I = C0;
		vec3 Cm = Rs - T121;
		for ( int m = 1; m <= 2; ++ m ) {
			Cm *= r123;
			vec3 Sm = 2.0 * evalSensitivity( float( m ) * OPD, float( m ) * phi );
			I += Cm * Sm;
		}
		return max( I, vec3( 0.0 ) );
	}
#endif`;
  var R_ = `#ifdef USE_BUMPMAP
	uniform sampler2D bumpMap;
	uniform float bumpScale;
	vec2 dHdxy_fwd() {
		vec2 dSTdx = dFdx( vBumpMapUv );
		vec2 dSTdy = dFdy( vBumpMapUv );
		float Hll = bumpScale * texture2D( bumpMap, vBumpMapUv ).x;
		float dBx = bumpScale * texture2D( bumpMap, vBumpMapUv + dSTdx ).x - Hll;
		float dBy = bumpScale * texture2D( bumpMap, vBumpMapUv + dSTdy ).x - Hll;
		return vec2( dBx, dBy );
	}
	vec3 perturbNormalArb( vec3 surf_pos, vec3 surf_norm, vec2 dHdxy, float faceDirection ) {
		vec3 vSigmaX = normalize( dFdx( surf_pos.xyz ) );
		vec3 vSigmaY = normalize( dFdy( surf_pos.xyz ) );
		vec3 vN = surf_norm;
		vec3 R1 = cross( vSigmaY, vN );
		vec3 R2 = cross( vN, vSigmaX );
		float fDet = dot( vSigmaX, R1 ) * faceDirection;
		vec3 vGrad = sign( fDet ) * ( dHdxy.x * R1 + dHdxy.y * R2 );
		return normalize( abs( fDet ) * surf_norm - vGrad );
	}
#endif`;
  var I_ = `#if NUM_CLIPPING_PLANES > 0
	vec4 plane;
	#ifdef ALPHA_TO_COVERAGE
		float distanceToPlane, distanceGradient;
		float clipOpacity = 1.0;
		#pragma unroll_loop_start
		for ( int i = 0; i < UNION_CLIPPING_PLANES; i ++ ) {
			plane = clippingPlanes[ i ];
			distanceToPlane = - dot( vClipPosition, plane.xyz ) + plane.w;
			distanceGradient = fwidth( distanceToPlane ) / 2.0;
			clipOpacity *= smoothstep( - distanceGradient, distanceGradient, distanceToPlane );
			if ( clipOpacity == 0.0 ) discard;
		}
		#pragma unroll_loop_end
		#if UNION_CLIPPING_PLANES < NUM_CLIPPING_PLANES
			float unionClipOpacity = 1.0;
			#pragma unroll_loop_start
			for ( int i = UNION_CLIPPING_PLANES; i < NUM_CLIPPING_PLANES; i ++ ) {
				plane = clippingPlanes[ i ];
				distanceToPlane = - dot( vClipPosition, plane.xyz ) + plane.w;
				distanceGradient = fwidth( distanceToPlane ) / 2.0;
				unionClipOpacity *= 1.0 - smoothstep( - distanceGradient, distanceGradient, distanceToPlane );
			}
			#pragma unroll_loop_end
			clipOpacity *= 1.0 - unionClipOpacity;
		#endif
		diffuseColor.a *= clipOpacity;
		if ( diffuseColor.a == 0.0 ) discard;
	#else
		#pragma unroll_loop_start
		for ( int i = 0; i < UNION_CLIPPING_PLANES; i ++ ) {
			plane = clippingPlanes[ i ];
			if ( dot( vClipPosition, plane.xyz ) > plane.w ) discard;
		}
		#pragma unroll_loop_end
		#if UNION_CLIPPING_PLANES < NUM_CLIPPING_PLANES
			bool clipped = true;
			#pragma unroll_loop_start
			for ( int i = UNION_CLIPPING_PLANES; i < NUM_CLIPPING_PLANES; i ++ ) {
				plane = clippingPlanes[ i ];
				clipped = ( dot( vClipPosition, plane.xyz ) > plane.w ) && clipped;
			}
			#pragma unroll_loop_end
			if ( clipped ) discard;
		#endif
	#endif
#endif`;
  var P_ = `#if NUM_CLIPPING_PLANES > 0
	varying vec3 vClipPosition;
	uniform vec4 clippingPlanes[ NUM_CLIPPING_PLANES ];
#endif`;
  var L_ = `#if NUM_CLIPPING_PLANES > 0
	varying vec3 vClipPosition;
#endif`;
  var D_ = `#if NUM_CLIPPING_PLANES > 0
	vClipPosition = - mvPosition.xyz;
#endif`;
  var U_ = `#if defined( USE_COLOR_ALPHA )
	diffuseColor *= vColor;
#elif defined( USE_COLOR )
	diffuseColor.rgb *= vColor;
#endif`;
  var N_ = `#if defined( USE_COLOR_ALPHA )
	varying vec4 vColor;
#elif defined( USE_COLOR )
	varying vec3 vColor;
#endif`;
  var F_ = `#if defined( USE_COLOR_ALPHA )
	varying vec4 vColor;
#elif defined( USE_COLOR ) || defined( USE_INSTANCING_COLOR ) || defined( USE_BATCHING_COLOR )
	varying vec3 vColor;
#endif`;
  var O_ = `#if defined( USE_COLOR_ALPHA )
	vColor = vec4( 1.0 );
#elif defined( USE_COLOR ) || defined( USE_INSTANCING_COLOR ) || defined( USE_BATCHING_COLOR )
	vColor = vec3( 1.0 );
#endif
#ifdef USE_COLOR
	vColor *= color;
#endif
#ifdef USE_INSTANCING_COLOR
	vColor.xyz *= instanceColor.xyz;
#endif
#ifdef USE_BATCHING_COLOR
	vec3 batchingColor = getBatchingColor( getIndirectIndex( gl_DrawID ) );
	vColor.xyz *= batchingColor.xyz;
#endif`;
  var B_ = `#define PI 3.141592653589793
#define PI2 6.283185307179586
#define PI_HALF 1.5707963267948966
#define RECIPROCAL_PI 0.3183098861837907
#define RECIPROCAL_PI2 0.15915494309189535
#define EPSILON 1e-6
#ifndef saturate
#define saturate( a ) clamp( a, 0.0, 1.0 )
#endif
#define whiteComplement( a ) ( 1.0 - saturate( a ) )
float pow2( const in float x ) { return x*x; }
vec3 pow2( const in vec3 x ) { return x*x; }
float pow3( const in float x ) { return x*x*x; }
float pow4( const in float x ) { float x2 = x*x; return x2*x2; }
float max3( const in vec3 v ) { return max( max( v.x, v.y ), v.z ); }
float average( const in vec3 v ) { return dot( v, vec3( 0.3333333 ) ); }
highp float rand( const in vec2 uv ) {
	const highp float a = 12.9898, b = 78.233, c = 43758.5453;
	highp float dt = dot( uv.xy, vec2( a,b ) ), sn = mod( dt, PI );
	return fract( sin( sn ) * c );
}
#ifdef HIGH_PRECISION
	float precisionSafeLength( vec3 v ) { return length( v ); }
#else
	float precisionSafeLength( vec3 v ) {
		float maxComponent = max3( abs( v ) );
		return length( v / maxComponent ) * maxComponent;
	}
#endif
struct IncidentLight {
	vec3 color;
	vec3 direction;
	bool visible;
};
struct ReflectedLight {
	vec3 directDiffuse;
	vec3 directSpecular;
	vec3 indirectDiffuse;
	vec3 indirectSpecular;
};
#ifdef USE_ALPHAHASH
	varying vec3 vPosition;
#endif
vec3 transformDirection( in vec3 dir, in mat4 matrix ) {
	return normalize( ( matrix * vec4( dir, 0.0 ) ).xyz );
}
vec3 inverseTransformDirection( in vec3 dir, in mat4 matrix ) {
	return normalize( ( vec4( dir, 0.0 ) * matrix ).xyz );
}
mat3 transposeMat3( const in mat3 m ) {
	mat3 tmp;
	tmp[ 0 ] = vec3( m[ 0 ].x, m[ 1 ].x, m[ 2 ].x );
	tmp[ 1 ] = vec3( m[ 0 ].y, m[ 1 ].y, m[ 2 ].y );
	tmp[ 2 ] = vec3( m[ 0 ].z, m[ 1 ].z, m[ 2 ].z );
	return tmp;
}
bool isPerspectiveMatrix( mat4 m ) {
	return m[ 2 ][ 3 ] == - 1.0;
}
vec2 equirectUv( in vec3 dir ) {
	float u = atan( dir.z, dir.x ) * RECIPROCAL_PI2 + 0.5;
	float v = asin( clamp( dir.y, - 1.0, 1.0 ) ) * RECIPROCAL_PI + 0.5;
	return vec2( u, v );
}
vec3 BRDF_Lambert( const in vec3 diffuseColor ) {
	return RECIPROCAL_PI * diffuseColor;
}
vec3 F_Schlick( const in vec3 f0, const in float f90, const in float dotVH ) {
	float fresnel = exp2( ( - 5.55473 * dotVH - 6.98316 ) * dotVH );
	return f0 * ( 1.0 - fresnel ) + ( f90 * fresnel );
}
float F_Schlick( const in float f0, const in float f90, const in float dotVH ) {
	float fresnel = exp2( ( - 5.55473 * dotVH - 6.98316 ) * dotVH );
	return f0 * ( 1.0 - fresnel ) + ( f90 * fresnel );
} // validated`;
  var z_ = `#ifdef ENVMAP_TYPE_CUBE_UV
	#define cubeUV_minMipLevel 4.0
	#define cubeUV_minTileSize 16.0
	float getFace( vec3 direction ) {
		vec3 absDirection = abs( direction );
		float face = - 1.0;
		if ( absDirection.x > absDirection.z ) {
			if ( absDirection.x > absDirection.y )
				face = direction.x > 0.0 ? 0.0 : 3.0;
			else
				face = direction.y > 0.0 ? 1.0 : 4.0;
		} else {
			if ( absDirection.z > absDirection.y )
				face = direction.z > 0.0 ? 2.0 : 5.0;
			else
				face = direction.y > 0.0 ? 1.0 : 4.0;
		}
		return face;
	}
	vec2 getUV( vec3 direction, float face ) {
		vec2 uv;
		if ( face == 0.0 ) {
			uv = vec2( direction.z, direction.y ) / abs( direction.x );
		} else if ( face == 1.0 ) {
			uv = vec2( - direction.x, - direction.z ) / abs( direction.y );
		} else if ( face == 2.0 ) {
			uv = vec2( - direction.x, direction.y ) / abs( direction.z );
		} else if ( face == 3.0 ) {
			uv = vec2( - direction.z, direction.y ) / abs( direction.x );
		} else if ( face == 4.0 ) {
			uv = vec2( - direction.x, direction.z ) / abs( direction.y );
		} else {
			uv = vec2( direction.x, direction.y ) / abs( direction.z );
		}
		return 0.5 * ( uv + 1.0 );
	}
	vec3 bilinearCubeUV( sampler2D envMap, vec3 direction, float mipInt ) {
		float face = getFace( direction );
		float filterInt = max( cubeUV_minMipLevel - mipInt, 0.0 );
		mipInt = max( mipInt, cubeUV_minMipLevel );
		float faceSize = exp2( mipInt );
		highp vec2 uv = getUV( direction, face ) * ( faceSize - 2.0 ) + 1.0;
		if ( face > 2.0 ) {
			uv.y += faceSize;
			face -= 3.0;
		}
		uv.x += face * faceSize;
		uv.x += filterInt * 3.0 * cubeUV_minTileSize;
		uv.y += 4.0 * ( exp2( CUBEUV_MAX_MIP ) - faceSize );
		uv.x *= CUBEUV_TEXEL_WIDTH;
		uv.y *= CUBEUV_TEXEL_HEIGHT;
		#ifdef texture2DGradEXT
			return texture2DGradEXT( envMap, uv, vec2( 0.0 ), vec2( 0.0 ) ).rgb;
		#else
			return texture2D( envMap, uv ).rgb;
		#endif
	}
	#define cubeUV_r0 1.0
	#define cubeUV_m0 - 2.0
	#define cubeUV_r1 0.8
	#define cubeUV_m1 - 1.0
	#define cubeUV_r4 0.4
	#define cubeUV_m4 2.0
	#define cubeUV_r5 0.305
	#define cubeUV_m5 3.0
	#define cubeUV_r6 0.21
	#define cubeUV_m6 4.0
	float roughnessToMip( float roughness ) {
		float mip = 0.0;
		if ( roughness >= cubeUV_r1 ) {
			mip = ( cubeUV_r0 - roughness ) * ( cubeUV_m1 - cubeUV_m0 ) / ( cubeUV_r0 - cubeUV_r1 ) + cubeUV_m0;
		} else if ( roughness >= cubeUV_r4 ) {
			mip = ( cubeUV_r1 - roughness ) * ( cubeUV_m4 - cubeUV_m1 ) / ( cubeUV_r1 - cubeUV_r4 ) + cubeUV_m1;
		} else if ( roughness >= cubeUV_r5 ) {
			mip = ( cubeUV_r4 - roughness ) * ( cubeUV_m5 - cubeUV_m4 ) / ( cubeUV_r4 - cubeUV_r5 ) + cubeUV_m4;
		} else if ( roughness >= cubeUV_r6 ) {
			mip = ( cubeUV_r5 - roughness ) * ( cubeUV_m6 - cubeUV_m5 ) / ( cubeUV_r5 - cubeUV_r6 ) + cubeUV_m5;
		} else {
			mip = - 2.0 * log2( 1.16 * roughness );		}
		return mip;
	}
	vec4 textureCubeUV( sampler2D envMap, vec3 sampleDir, float roughness ) {
		float mip = clamp( roughnessToMip( roughness ), cubeUV_m0, CUBEUV_MAX_MIP );
		float mipF = fract( mip );
		float mipInt = floor( mip );
		vec3 color0 = bilinearCubeUV( envMap, sampleDir, mipInt );
		if ( mipF == 0.0 ) {
			return vec4( color0, 1.0 );
		} else {
			vec3 color1 = bilinearCubeUV( envMap, sampleDir, mipInt + 1.0 );
			return vec4( mix( color0, color1, mipF ), 1.0 );
		}
	}
#endif`;
  var k_ = `vec3 transformedNormal = objectNormal;
#ifdef USE_TANGENT
	vec3 transformedTangent = objectTangent;
#endif
#ifdef USE_BATCHING
	mat3 bm = mat3( batchingMatrix );
	transformedNormal /= vec3( dot( bm[ 0 ], bm[ 0 ] ), dot( bm[ 1 ], bm[ 1 ] ), dot( bm[ 2 ], bm[ 2 ] ) );
	transformedNormal = bm * transformedNormal;
	#ifdef USE_TANGENT
		transformedTangent = bm * transformedTangent;
	#endif
#endif
#ifdef USE_INSTANCING
	mat3 im = mat3( instanceMatrix );
	transformedNormal /= vec3( dot( im[ 0 ], im[ 0 ] ), dot( im[ 1 ], im[ 1 ] ), dot( im[ 2 ], im[ 2 ] ) );
	transformedNormal = im * transformedNormal;
	#ifdef USE_TANGENT
		transformedTangent = im * transformedTangent;
	#endif
#endif
transformedNormal = normalMatrix * transformedNormal;
#ifdef FLIP_SIDED
	transformedNormal = - transformedNormal;
#endif
#ifdef USE_TANGENT
	transformedTangent = ( modelViewMatrix * vec4( transformedTangent, 0.0 ) ).xyz;
	#ifdef FLIP_SIDED
		transformedTangent = - transformedTangent;
	#endif
#endif`;
  var V_ = `#ifdef USE_DISPLACEMENTMAP
	uniform sampler2D displacementMap;
	uniform float displacementScale;
	uniform float displacementBias;
#endif`;
  var H_ = `#ifdef USE_DISPLACEMENTMAP
	transformed += normalize( objectNormal ) * ( texture2D( displacementMap, vDisplacementMapUv ).x * displacementScale + displacementBias );
#endif`;
  var G_ = `#ifdef USE_EMISSIVEMAP
	vec4 emissiveColor = texture2D( emissiveMap, vEmissiveMapUv );
	#ifdef DECODE_VIDEO_TEXTURE_EMISSIVE
		emissiveColor = sRGBTransferEOTF( emissiveColor );
	#endif
	totalEmissiveRadiance *= emissiveColor.rgb;
#endif`;
  var W_ = `#ifdef USE_EMISSIVEMAP
	uniform sampler2D emissiveMap;
#endif`;
  var X_ = "gl_FragColor = linearToOutputTexel( gl_FragColor );";
  var q_ = `vec4 LinearTransferOETF( in vec4 value ) {
	return value;
}
vec4 sRGBTransferEOTF( in vec4 value ) {
	return vec4( mix( pow( value.rgb * 0.9478672986 + vec3( 0.0521327014 ), vec3( 2.4 ) ), value.rgb * 0.0773993808, vec3( lessThanEqual( value.rgb, vec3( 0.04045 ) ) ) ), value.a );
}
vec4 sRGBTransferOETF( in vec4 value ) {
	return vec4( mix( pow( value.rgb, vec3( 0.41666 ) ) * 1.055 - vec3( 0.055 ), value.rgb * 12.92, vec3( lessThanEqual( value.rgb, vec3( 0.0031308 ) ) ) ), value.a );
}`;
  var Y_ = `#ifdef USE_ENVMAP
	#ifdef ENV_WORLDPOS
		vec3 cameraToFrag;
		if ( isOrthographic ) {
			cameraToFrag = normalize( vec3( - viewMatrix[ 0 ][ 2 ], - viewMatrix[ 1 ][ 2 ], - viewMatrix[ 2 ][ 2 ] ) );
		} else {
			cameraToFrag = normalize( vWorldPosition - cameraPosition );
		}
		vec3 worldNormal = inverseTransformDirection( normal, viewMatrix );
		#ifdef ENVMAP_MODE_REFLECTION
			vec3 reflectVec = reflect( cameraToFrag, worldNormal );
		#else
			vec3 reflectVec = refract( cameraToFrag, worldNormal, refractionRatio );
		#endif
	#else
		vec3 reflectVec = vReflect;
	#endif
	#ifdef ENVMAP_TYPE_CUBE
		vec4 envColor = textureCube( envMap, envMapRotation * vec3( flipEnvMap * reflectVec.x, reflectVec.yz ) );
	#else
		vec4 envColor = vec4( 0.0 );
	#endif
	#ifdef ENVMAP_BLENDING_MULTIPLY
		outgoingLight = mix( outgoingLight, outgoingLight * envColor.xyz, specularStrength * reflectivity );
	#elif defined( ENVMAP_BLENDING_MIX )
		outgoingLight = mix( outgoingLight, envColor.xyz, specularStrength * reflectivity );
	#elif defined( ENVMAP_BLENDING_ADD )
		outgoingLight += envColor.xyz * specularStrength * reflectivity;
	#endif
#endif`;
  var Z_ = `#ifdef USE_ENVMAP
	uniform float envMapIntensity;
	uniform float flipEnvMap;
	uniform mat3 envMapRotation;
	#ifdef ENVMAP_TYPE_CUBE
		uniform samplerCube envMap;
	#else
		uniform sampler2D envMap;
	#endif
	
#endif`;
  var J_ = `#ifdef USE_ENVMAP
	uniform float reflectivity;
	#if defined( USE_BUMPMAP ) || defined( USE_NORMALMAP ) || defined( PHONG ) || defined( LAMBERT )
		#define ENV_WORLDPOS
	#endif
	#ifdef ENV_WORLDPOS
		varying vec3 vWorldPosition;
		uniform float refractionRatio;
	#else
		varying vec3 vReflect;
	#endif
#endif`;
  var $_ = `#ifdef USE_ENVMAP
	#if defined( USE_BUMPMAP ) || defined( USE_NORMALMAP ) || defined( PHONG ) || defined( LAMBERT )
		#define ENV_WORLDPOS
	#endif
	#ifdef ENV_WORLDPOS
		
		varying vec3 vWorldPosition;
	#else
		varying vec3 vReflect;
		uniform float refractionRatio;
	#endif
#endif`;
  var K_ = `#ifdef USE_ENVMAP
	#ifdef ENV_WORLDPOS
		vWorldPosition = worldPosition.xyz;
	#else
		vec3 cameraToVertex;
		if ( isOrthographic ) {
			cameraToVertex = normalize( vec3( - viewMatrix[ 0 ][ 2 ], - viewMatrix[ 1 ][ 2 ], - viewMatrix[ 2 ][ 2 ] ) );
		} else {
			cameraToVertex = normalize( worldPosition.xyz - cameraPosition );
		}
		vec3 worldNormal = inverseTransformDirection( transformedNormal, viewMatrix );
		#ifdef ENVMAP_MODE_REFLECTION
			vReflect = reflect( cameraToVertex, worldNormal );
		#else
			vReflect = refract( cameraToVertex, worldNormal, refractionRatio );
		#endif
	#endif
#endif`;
  var Q_ = `#ifdef USE_FOG
	vFogDepth = - mvPosition.z;
#endif`;
  var j_ = `#ifdef USE_FOG
	varying float vFogDepth;
#endif`;
  var tx = `#ifdef USE_FOG
	#ifdef FOG_EXP2
		float fogFactor = 1.0 - exp( - fogDensity * fogDensity * vFogDepth * vFogDepth );
	#else
		float fogFactor = smoothstep( fogNear, fogFar, vFogDepth );
	#endif
	gl_FragColor.rgb = mix( gl_FragColor.rgb, fogColor, fogFactor );
#endif`;
  var ex = `#ifdef USE_FOG
	uniform vec3 fogColor;
	varying float vFogDepth;
	#ifdef FOG_EXP2
		uniform float fogDensity;
	#else
		uniform float fogNear;
		uniform float fogFar;
	#endif
#endif`;
  var nx = `#ifdef USE_GRADIENTMAP
	uniform sampler2D gradientMap;
#endif
vec3 getGradientIrradiance( vec3 normal, vec3 lightDirection ) {
	float dotNL = dot( normal, lightDirection );
	vec2 coord = vec2( dotNL * 0.5 + 0.5, 0.0 );
	#ifdef USE_GRADIENTMAP
		return vec3( texture2D( gradientMap, coord ).r );
	#else
		vec2 fw = fwidth( coord ) * 0.5;
		return mix( vec3( 0.7 ), vec3( 1.0 ), smoothstep( 0.7 - fw.x, 0.7 + fw.x, coord.x ) );
	#endif
}`;
  var ix = `#ifdef USE_LIGHTMAP
	uniform sampler2D lightMap;
	uniform float lightMapIntensity;
#endif`;
  var sx = `LambertMaterial material;
material.diffuseColor = diffuseColor.rgb;
material.specularStrength = specularStrength;`;
  var rx = `varying vec3 vViewPosition;
struct LambertMaterial {
	vec3 diffuseColor;
	float specularStrength;
};
void RE_Direct_Lambert( const in IncidentLight directLight, const in vec3 geometryPosition, const in vec3 geometryNormal, const in vec3 geometryViewDir, const in vec3 geometryClearcoatNormal, const in LambertMaterial material, inout ReflectedLight reflectedLight ) {
	float dotNL = saturate( dot( geometryNormal, directLight.direction ) );
	vec3 irradiance = dotNL * directLight.color;
	reflectedLight.directDiffuse += irradiance * BRDF_Lambert( material.diffuseColor );
}
void RE_IndirectDiffuse_Lambert( const in vec3 irradiance, const in vec3 geometryPosition, const in vec3 geometryNormal, const in vec3 geometryViewDir, const in vec3 geometryClearcoatNormal, const in LambertMaterial material, inout ReflectedLight reflectedLight ) {
	reflectedLight.indirectDiffuse += irradiance * BRDF_Lambert( material.diffuseColor );
}
#define RE_Direct				RE_Direct_Lambert
#define RE_IndirectDiffuse		RE_IndirectDiffuse_Lambert`;
  var ax = `uniform bool receiveShadow;
uniform vec3 ambientLightColor;
#if defined( USE_LIGHT_PROBES )
	uniform vec3 lightProbe[ 9 ];
#endif
vec3 shGetIrradianceAt( in vec3 normal, in vec3 shCoefficients[ 9 ] ) {
	float x = normal.x, y = normal.y, z = normal.z;
	vec3 result = shCoefficients[ 0 ] * 0.886227;
	result += shCoefficients[ 1 ] * 2.0 * 0.511664 * y;
	result += shCoefficients[ 2 ] * 2.0 * 0.511664 * z;
	result += shCoefficients[ 3 ] * 2.0 * 0.511664 * x;
	result += shCoefficients[ 4 ] * 2.0 * 0.429043 * x * y;
	result += shCoefficients[ 5 ] * 2.0 * 0.429043 * y * z;
	result += shCoefficients[ 6 ] * ( 0.743125 * z * z - 0.247708 );
	result += shCoefficients[ 7 ] * 2.0 * 0.429043 * x * z;
	result += shCoefficients[ 8 ] * 0.429043 * ( x * x - y * y );
	return result;
}
vec3 getLightProbeIrradiance( const in vec3 lightProbe[ 9 ], const in vec3 normal ) {
	vec3 worldNormal = inverseTransformDirection( normal, viewMatrix );
	vec3 irradiance = shGetIrradianceAt( worldNormal, lightProbe );
	return irradiance;
}
vec3 getAmbientLightIrradiance( const in vec3 ambientLightColor ) {
	vec3 irradiance = ambientLightColor;
	return irradiance;
}
float getDistanceAttenuation( const in float lightDistance, const in float cutoffDistance, const in float decayExponent ) {
	float distanceFalloff = 1.0 / max( pow( lightDistance, decayExponent ), 0.01 );
	if ( cutoffDistance > 0.0 ) {
		distanceFalloff *= pow2( saturate( 1.0 - pow4( lightDistance / cutoffDistance ) ) );
	}
	return distanceFalloff;
}
float getSpotAttenuation( const in float coneCosine, const in float penumbraCosine, const in float angleCosine ) {
	return smoothstep( coneCosine, penumbraCosine, angleCosine );
}
#if NUM_DIR_LIGHTS > 0
	struct DirectionalLight {
		vec3 direction;
		vec3 color;
	};
	uniform DirectionalLight directionalLights[ NUM_DIR_LIGHTS ];
	void getDirectionalLightInfo( const in DirectionalLight directionalLight, out IncidentLight light ) {
		light.color = directionalLight.color;
		light.direction = directionalLight.direction;
		light.visible = true;
	}
#endif
#if NUM_POINT_LIGHTS > 0
	struct PointLight {
		vec3 position;
		vec3 color;
		float distance;
		float decay;
	};
	uniform PointLight pointLights[ NUM_POINT_LIGHTS ];
	void getPointLightInfo( const in PointLight pointLight, const in vec3 geometryPosition, out IncidentLight light ) {
		vec3 lVector = pointLight.position - geometryPosition;
		light.direction = normalize( lVector );
		float lightDistance = length( lVector );
		light.color = pointLight.color;
		light.color *= getDistanceAttenuation( lightDistance, pointLight.distance, pointLight.decay );
		light.visible = ( light.color != vec3( 0.0 ) );
	}
#endif
#if NUM_SPOT_LIGHTS > 0
	struct SpotLight {
		vec3 position;
		vec3 direction;
		vec3 color;
		float distance;
		float decay;
		float coneCos;
		float penumbraCos;
	};
	uniform SpotLight spotLights[ NUM_SPOT_LIGHTS ];
	void getSpotLightInfo( const in SpotLight spotLight, const in vec3 geometryPosition, out IncidentLight light ) {
		vec3 lVector = spotLight.position - geometryPosition;
		light.direction = normalize( lVector );
		float angleCos = dot( light.direction, spotLight.direction );
		float spotAttenuation = getSpotAttenuation( spotLight.coneCos, spotLight.penumbraCos, angleCos );
		if ( spotAttenuation > 0.0 ) {
			float lightDistance = length( lVector );
			light.color = spotLight.color * spotAttenuation;
			light.color *= getDistanceAttenuation( lightDistance, spotLight.distance, spotLight.decay );
			light.visible = ( light.color != vec3( 0.0 ) );
		} else {
			light.color = vec3( 0.0 );
			light.visible = false;
		}
	}
#endif
#if NUM_RECT_AREA_LIGHTS > 0
	struct RectAreaLight {
		vec3 color;
		vec3 position;
		vec3 halfWidth;
		vec3 halfHeight;
	};
	uniform sampler2D ltc_1;	uniform sampler2D ltc_2;
	uniform RectAreaLight rectAreaLights[ NUM_RECT_AREA_LIGHTS ];
#endif
#if NUM_HEMI_LIGHTS > 0
	struct HemisphereLight {
		vec3 direction;
		vec3 skyColor;
		vec3 groundColor;
	};
	uniform HemisphereLight hemisphereLights[ NUM_HEMI_LIGHTS ];
	vec3 getHemisphereLightIrradiance( const in HemisphereLight hemiLight, const in vec3 normal ) {
		float dotNL = dot( normal, hemiLight.direction );
		float hemiDiffuseWeight = 0.5 * dotNL + 0.5;
		vec3 irradiance = mix( hemiLight.groundColor, hemiLight.skyColor, hemiDiffuseWeight );
		return irradiance;
	}
#endif`;
  var ox = `#ifdef USE_ENVMAP
	vec3 getIBLIrradiance( const in vec3 normal ) {
		#ifdef ENVMAP_TYPE_CUBE_UV
			vec3 worldNormal = inverseTransformDirection( normal, viewMatrix );
			vec4 envMapColor = textureCubeUV( envMap, envMapRotation * worldNormal, 1.0 );
			return PI * envMapColor.rgb * envMapIntensity;
		#else
			return vec3( 0.0 );
		#endif
	}
	vec3 getIBLRadiance( const in vec3 viewDir, const in vec3 normal, const in float roughness ) {
		#ifdef ENVMAP_TYPE_CUBE_UV
			vec3 reflectVec = reflect( - viewDir, normal );
			reflectVec = normalize( mix( reflectVec, normal, roughness * roughness) );
			reflectVec = inverseTransformDirection( reflectVec, viewMatrix );
			vec4 envMapColor = textureCubeUV( envMap, envMapRotation * reflectVec, roughness );
			return envMapColor.rgb * envMapIntensity;
		#else
			return vec3( 0.0 );
		#endif
	}
	#ifdef USE_ANISOTROPY
		vec3 getIBLAnisotropyRadiance( const in vec3 viewDir, const in vec3 normal, const in float roughness, const in vec3 bitangent, const in float anisotropy ) {
			#ifdef ENVMAP_TYPE_CUBE_UV
				vec3 bentNormal = cross( bitangent, viewDir );
				bentNormal = normalize( cross( bentNormal, bitangent ) );
				bentNormal = normalize( mix( bentNormal, normal, pow2( pow2( 1.0 - anisotropy * ( 1.0 - roughness ) ) ) ) );
				return getIBLRadiance( viewDir, bentNormal, roughness );
			#else
				return vec3( 0.0 );
			#endif
		}
	#endif
#endif`;
  var lx = `ToonMaterial material;
material.diffuseColor = diffuseColor.rgb;`;
  var cx = `varying vec3 vViewPosition;
struct ToonMaterial {
	vec3 diffuseColor;
};
void RE_Direct_Toon( const in IncidentLight directLight, const in vec3 geometryPosition, const in vec3 geometryNormal, const in vec3 geometryViewDir, const in vec3 geometryClearcoatNormal, const in ToonMaterial material, inout ReflectedLight reflectedLight ) {
	vec3 irradiance = getGradientIrradiance( geometryNormal, directLight.direction ) * directLight.color;
	reflectedLight.directDiffuse += irradiance * BRDF_Lambert( material.diffuseColor );
}
void RE_IndirectDiffuse_Toon( const in vec3 irradiance, const in vec3 geometryPosition, const in vec3 geometryNormal, const in vec3 geometryViewDir, const in vec3 geometryClearcoatNormal, const in ToonMaterial material, inout ReflectedLight reflectedLight ) {
	reflectedLight.indirectDiffuse += irradiance * BRDF_Lambert( material.diffuseColor );
}
#define RE_Direct				RE_Direct_Toon
#define RE_IndirectDiffuse		RE_IndirectDiffuse_Toon`;
  var hx = `BlinnPhongMaterial material;
material.diffuseColor = diffuseColor.rgb;
material.specularColor = specular;
material.specularShininess = shininess;
material.specularStrength = specularStrength;`;
  var ux = `varying vec3 vViewPosition;
struct BlinnPhongMaterial {
	vec3 diffuseColor;
	vec3 specularColor;
	float specularShininess;
	float specularStrength;
};
void RE_Direct_BlinnPhong( const in IncidentLight directLight, const in vec3 geometryPosition, const in vec3 geometryNormal, const in vec3 geometryViewDir, const in vec3 geometryClearcoatNormal, const in BlinnPhongMaterial material, inout ReflectedLight reflectedLight ) {
	float dotNL = saturate( dot( geometryNormal, directLight.direction ) );
	vec3 irradiance = dotNL * directLight.color;
	reflectedLight.directDiffuse += irradiance * BRDF_Lambert( material.diffuseColor );
	reflectedLight.directSpecular += irradiance * BRDF_BlinnPhong( directLight.direction, geometryViewDir, geometryNormal, material.specularColor, material.specularShininess ) * material.specularStrength;
}
void RE_IndirectDiffuse_BlinnPhong( const in vec3 irradiance, const in vec3 geometryPosition, const in vec3 geometryNormal, const in vec3 geometryViewDir, const in vec3 geometryClearcoatNormal, const in BlinnPhongMaterial material, inout ReflectedLight reflectedLight ) {
	reflectedLight.indirectDiffuse += irradiance * BRDF_Lambert( material.diffuseColor );
}
#define RE_Direct				RE_Direct_BlinnPhong
#define RE_IndirectDiffuse		RE_IndirectDiffuse_BlinnPhong`;
  var dx = `PhysicalMaterial material;
material.diffuseColor = diffuseColor.rgb * ( 1.0 - metalnessFactor );
vec3 dxy = max( abs( dFdx( nonPerturbedNormal ) ), abs( dFdy( nonPerturbedNormal ) ) );
float geometryRoughness = max( max( dxy.x, dxy.y ), dxy.z );
material.roughness = max( roughnessFactor, 0.0525 );material.roughness += geometryRoughness;
material.roughness = min( material.roughness, 1.0 );
#ifdef IOR
	material.ior = ior;
	#ifdef USE_SPECULAR
		float specularIntensityFactor = specularIntensity;
		vec3 specularColorFactor = specularColor;
		#ifdef USE_SPECULAR_COLORMAP
			specularColorFactor *= texture2D( specularColorMap, vSpecularColorMapUv ).rgb;
		#endif
		#ifdef USE_SPECULAR_INTENSITYMAP
			specularIntensityFactor *= texture2D( specularIntensityMap, vSpecularIntensityMapUv ).a;
		#endif
		material.specularF90 = mix( specularIntensityFactor, 1.0, metalnessFactor );
	#else
		float specularIntensityFactor = 1.0;
		vec3 specularColorFactor = vec3( 1.0 );
		material.specularF90 = 1.0;
	#endif
	material.specularColor = mix( min( pow2( ( material.ior - 1.0 ) / ( material.ior + 1.0 ) ) * specularColorFactor, vec3( 1.0 ) ) * specularIntensityFactor, diffuseColor.rgb, metalnessFactor );
#else
	material.specularColor = mix( vec3( 0.04 ), diffuseColor.rgb, metalnessFactor );
	material.specularF90 = 1.0;
#endif
#ifdef USE_CLEARCOAT
	material.clearcoat = clearcoat;
	material.clearcoatRoughness = clearcoatRoughness;
	material.clearcoatF0 = vec3( 0.04 );
	material.clearcoatF90 = 1.0;
	#ifdef USE_CLEARCOATMAP
		material.clearcoat *= texture2D( clearcoatMap, vClearcoatMapUv ).x;
	#endif
	#ifdef USE_CLEARCOAT_ROUGHNESSMAP
		material.clearcoatRoughness *= texture2D( clearcoatRoughnessMap, vClearcoatRoughnessMapUv ).y;
	#endif
	material.clearcoat = saturate( material.clearcoat );	material.clearcoatRoughness = max( material.clearcoatRoughness, 0.0525 );
	material.clearcoatRoughness += geometryRoughness;
	material.clearcoatRoughness = min( material.clearcoatRoughness, 1.0 );
#endif
#ifdef USE_DISPERSION
	material.dispersion = dispersion;
#endif
#ifdef USE_IRIDESCENCE
	material.iridescence = iridescence;
	material.iridescenceIOR = iridescenceIOR;
	#ifdef USE_IRIDESCENCEMAP
		material.iridescence *= texture2D( iridescenceMap, vIridescenceMapUv ).r;
	#endif
	#ifdef USE_IRIDESCENCE_THICKNESSMAP
		material.iridescenceThickness = (iridescenceThicknessMaximum - iridescenceThicknessMinimum) * texture2D( iridescenceThicknessMap, vIridescenceThicknessMapUv ).g + iridescenceThicknessMinimum;
	#else
		material.iridescenceThickness = iridescenceThicknessMaximum;
	#endif
#endif
#ifdef USE_SHEEN
	material.sheenColor = sheenColor;
	#ifdef USE_SHEEN_COLORMAP
		material.sheenColor *= texture2D( sheenColorMap, vSheenColorMapUv ).rgb;
	#endif
	material.sheenRoughness = clamp( sheenRoughness, 0.07, 1.0 );
	#ifdef USE_SHEEN_ROUGHNESSMAP
		material.sheenRoughness *= texture2D( sheenRoughnessMap, vSheenRoughnessMapUv ).a;
	#endif
#endif
#ifdef USE_ANISOTROPY
	#ifdef USE_ANISOTROPYMAP
		mat2 anisotropyMat = mat2( anisotropyVector.x, anisotropyVector.y, - anisotropyVector.y, anisotropyVector.x );
		vec3 anisotropyPolar = texture2D( anisotropyMap, vAnisotropyMapUv ).rgb;
		vec2 anisotropyV = anisotropyMat * normalize( 2.0 * anisotropyPolar.rg - vec2( 1.0 ) ) * anisotropyPolar.b;
	#else
		vec2 anisotropyV = anisotropyVector;
	#endif
	material.anisotropy = length( anisotropyV );
	if( material.anisotropy == 0.0 ) {
		anisotropyV = vec2( 1.0, 0.0 );
	} else {
		anisotropyV /= material.anisotropy;
		material.anisotropy = saturate( material.anisotropy );
	}
	material.alphaT = mix( pow2( material.roughness ), 1.0, pow2( material.anisotropy ) );
	material.anisotropyT = tbn[ 0 ] * anisotropyV.x + tbn[ 1 ] * anisotropyV.y;
	material.anisotropyB = tbn[ 1 ] * anisotropyV.x - tbn[ 0 ] * anisotropyV.y;
#endif`;
  var fx = `struct PhysicalMaterial {
	vec3 diffuseColor;
	float roughness;
	vec3 specularColor;
	float specularF90;
	float dispersion;
	#ifdef USE_CLEARCOAT
		float clearcoat;
		float clearcoatRoughness;
		vec3 clearcoatF0;
		float clearcoatF90;
	#endif
	#ifdef USE_IRIDESCENCE
		float iridescence;
		float iridescenceIOR;
		float iridescenceThickness;
		vec3 iridescenceFresnel;
		vec3 iridescenceF0;
	#endif
	#ifdef USE_SHEEN
		vec3 sheenColor;
		float sheenRoughness;
	#endif
	#ifdef IOR
		float ior;
	#endif
	#ifdef USE_TRANSMISSION
		float transmission;
		float transmissionAlpha;
		float thickness;
		float attenuationDistance;
		vec3 attenuationColor;
	#endif
	#ifdef USE_ANISOTROPY
		float anisotropy;
		float alphaT;
		vec3 anisotropyT;
		vec3 anisotropyB;
	#endif
};
vec3 clearcoatSpecularDirect = vec3( 0.0 );
vec3 clearcoatSpecularIndirect = vec3( 0.0 );
vec3 sheenSpecularDirect = vec3( 0.0 );
vec3 sheenSpecularIndirect = vec3(0.0 );
vec3 Schlick_to_F0( const in vec3 f, const in float f90, const in float dotVH ) {
    float x = clamp( 1.0 - dotVH, 0.0, 1.0 );
    float x2 = x * x;
    float x5 = clamp( x * x2 * x2, 0.0, 0.9999 );
    return ( f - vec3( f90 ) * x5 ) / ( 1.0 - x5 );
}
float V_GGX_SmithCorrelated( const in float alpha, const in float dotNL, const in float dotNV ) {
	float a2 = pow2( alpha );
	float gv = dotNL * sqrt( a2 + ( 1.0 - a2 ) * pow2( dotNV ) );
	float gl = dotNV * sqrt( a2 + ( 1.0 - a2 ) * pow2( dotNL ) );
	return 0.5 / max( gv + gl, EPSILON );
}
float D_GGX( const in float alpha, const in float dotNH ) {
	float a2 = pow2( alpha );
	float denom = pow2( dotNH ) * ( a2 - 1.0 ) + 1.0;
	return RECIPROCAL_PI * a2 / pow2( denom );
}
#ifdef USE_ANISOTROPY
	float V_GGX_SmithCorrelated_Anisotropic( const in float alphaT, const in float alphaB, const in float dotTV, const in float dotBV, const in float dotTL, const in float dotBL, const in float dotNV, const in float dotNL ) {
		float gv = dotNL * length( vec3( alphaT * dotTV, alphaB * dotBV, dotNV ) );
		float gl = dotNV * length( vec3( alphaT * dotTL, alphaB * dotBL, dotNL ) );
		float v = 0.5 / ( gv + gl );
		return saturate(v);
	}
	float D_GGX_Anisotropic( const in float alphaT, const in float alphaB, const in float dotNH, const in float dotTH, const in float dotBH ) {
		float a2 = alphaT * alphaB;
		highp vec3 v = vec3( alphaB * dotTH, alphaT * dotBH, a2 * dotNH );
		highp float v2 = dot( v, v );
		float w2 = a2 / v2;
		return RECIPROCAL_PI * a2 * pow2 ( w2 );
	}
#endif
#ifdef USE_CLEARCOAT
	vec3 BRDF_GGX_Clearcoat( const in vec3 lightDir, const in vec3 viewDir, const in vec3 normal, const in PhysicalMaterial material) {
		vec3 f0 = material.clearcoatF0;
		float f90 = material.clearcoatF90;
		float roughness = material.clearcoatRoughness;
		float alpha = pow2( roughness );
		vec3 halfDir = normalize( lightDir + viewDir );
		float dotNL = saturate( dot( normal, lightDir ) );
		float dotNV = saturate( dot( normal, viewDir ) );
		float dotNH = saturate( dot( normal, halfDir ) );
		float dotVH = saturate( dot( viewDir, halfDir ) );
		vec3 F = F_Schlick( f0, f90, dotVH );
		float V = V_GGX_SmithCorrelated( alpha, dotNL, dotNV );
		float D = D_GGX( alpha, dotNH );
		return F * ( V * D );
	}
#endif
vec3 BRDF_GGX( const in vec3 lightDir, const in vec3 viewDir, const in vec3 normal, const in PhysicalMaterial material ) {
	vec3 f0 = material.specularColor;
	float f90 = material.specularF90;
	float roughness = material.roughness;
	float alpha = pow2( roughness );
	vec3 halfDir = normalize( lightDir + viewDir );
	float dotNL = saturate( dot( normal, lightDir ) );
	float dotNV = saturate( dot( normal, viewDir ) );
	float dotNH = saturate( dot( normal, halfDir ) );
	float dotVH = saturate( dot( viewDir, halfDir ) );
	vec3 F = F_Schlick( f0, f90, dotVH );
	#ifdef USE_IRIDESCENCE
		F = mix( F, material.iridescenceFresnel, material.iridescence );
	#endif
	#ifdef USE_ANISOTROPY
		float dotTL = dot( material.anisotropyT, lightDir );
		float dotTV = dot( material.anisotropyT, viewDir );
		float dotTH = dot( material.anisotropyT, halfDir );
		float dotBL = dot( material.anisotropyB, lightDir );
		float dotBV = dot( material.anisotropyB, viewDir );
		float dotBH = dot( material.anisotropyB, halfDir );
		float V = V_GGX_SmithCorrelated_Anisotropic( material.alphaT, alpha, dotTV, dotBV, dotTL, dotBL, dotNV, dotNL );
		float D = D_GGX_Anisotropic( material.alphaT, alpha, dotNH, dotTH, dotBH );
	#else
		float V = V_GGX_SmithCorrelated( alpha, dotNL, dotNV );
		float D = D_GGX( alpha, dotNH );
	#endif
	return F * ( V * D );
}
vec2 LTC_Uv( const in vec3 N, const in vec3 V, const in float roughness ) {
	const float LUT_SIZE = 64.0;
	const float LUT_SCALE = ( LUT_SIZE - 1.0 ) / LUT_SIZE;
	const float LUT_BIAS = 0.5 / LUT_SIZE;
	float dotNV = saturate( dot( N, V ) );
	vec2 uv = vec2( roughness, sqrt( 1.0 - dotNV ) );
	uv = uv * LUT_SCALE + LUT_BIAS;
	return uv;
}
float LTC_ClippedSphereFormFactor( const in vec3 f ) {
	float l = length( f );
	return max( ( l * l + f.z ) / ( l + 1.0 ), 0.0 );
}
vec3 LTC_EdgeVectorFormFactor( const in vec3 v1, const in vec3 v2 ) {
	float x = dot( v1, v2 );
	float y = abs( x );
	float a = 0.8543985 + ( 0.4965155 + 0.0145206 * y ) * y;
	float b = 3.4175940 + ( 4.1616724 + y ) * y;
	float v = a / b;
	float theta_sintheta = ( x > 0.0 ) ? v : 0.5 * inversesqrt( max( 1.0 - x * x, 1e-7 ) ) - v;
	return cross( v1, v2 ) * theta_sintheta;
}
vec3 LTC_Evaluate( const in vec3 N, const in vec3 V, const in vec3 P, const in mat3 mInv, const in vec3 rectCoords[ 4 ] ) {
	vec3 v1 = rectCoords[ 1 ] - rectCoords[ 0 ];
	vec3 v2 = rectCoords[ 3 ] - rectCoords[ 0 ];
	vec3 lightNormal = cross( v1, v2 );
	if( dot( lightNormal, P - rectCoords[ 0 ] ) < 0.0 ) return vec3( 0.0 );
	vec3 T1, T2;
	T1 = normalize( V - N * dot( V, N ) );
	T2 = - cross( N, T1 );
	mat3 mat = mInv * transposeMat3( mat3( T1, T2, N ) );
	vec3 coords[ 4 ];
	coords[ 0 ] = mat * ( rectCoords[ 0 ] - P );
	coords[ 1 ] = mat * ( rectCoords[ 1 ] - P );
	coords[ 2 ] = mat * ( rectCoords[ 2 ] - P );
	coords[ 3 ] = mat * ( rectCoords[ 3 ] - P );
	coords[ 0 ] = normalize( coords[ 0 ] );
	coords[ 1 ] = normalize( coords[ 1 ] );
	coords[ 2 ] = normalize( coords[ 2 ] );
	coords[ 3 ] = normalize( coords[ 3 ] );
	vec3 vectorFormFactor = vec3( 0.0 );
	vectorFormFactor += LTC_EdgeVectorFormFactor( coords[ 0 ], coords[ 1 ] );
	vectorFormFactor += LTC_EdgeVectorFormFactor( coords[ 1 ], coords[ 2 ] );
	vectorFormFactor += LTC_EdgeVectorFormFactor( coords[ 2 ], coords[ 3 ] );
	vectorFormFactor += LTC_EdgeVectorFormFactor( coords[ 3 ], coords[ 0 ] );
	float result = LTC_ClippedSphereFormFactor( vectorFormFactor );
	return vec3( result );
}
#if defined( USE_SHEEN )
float D_Charlie( float roughness, float dotNH ) {
	float alpha = pow2( roughness );
	float invAlpha = 1.0 / alpha;
	float cos2h = dotNH * dotNH;
	float sin2h = max( 1.0 - cos2h, 0.0078125 );
	return ( 2.0 + invAlpha ) * pow( sin2h, invAlpha * 0.5 ) / ( 2.0 * PI );
}
float V_Neubelt( float dotNV, float dotNL ) {
	return saturate( 1.0 / ( 4.0 * ( dotNL + dotNV - dotNL * dotNV ) ) );
}
vec3 BRDF_Sheen( const in vec3 lightDir, const in vec3 viewDir, const in vec3 normal, vec3 sheenColor, const in float sheenRoughness ) {
	vec3 halfDir = normalize( lightDir + viewDir );
	float dotNL = saturate( dot( normal, lightDir ) );
	float dotNV = saturate( dot( normal, viewDir ) );
	float dotNH = saturate( dot( normal, halfDir ) );
	float D = D_Charlie( sheenRoughness, dotNH );
	float V = V_Neubelt( dotNV, dotNL );
	return sheenColor * ( D * V );
}
#endif
float IBLSheenBRDF( const in vec3 normal, const in vec3 viewDir, const in float roughness ) {
	float dotNV = saturate( dot( normal, viewDir ) );
	float r2 = roughness * roughness;
	float a = roughness < 0.25 ? -339.2 * r2 + 161.4 * roughness - 25.9 : -8.48 * r2 + 14.3 * roughness - 9.95;
	float b = roughness < 0.25 ? 44.0 * r2 - 23.7 * roughness + 3.26 : 1.97 * r2 - 3.27 * roughness + 0.72;
	float DG = exp( a * dotNV + b ) + ( roughness < 0.25 ? 0.0 : 0.1 * ( roughness - 0.25 ) );
	return saturate( DG * RECIPROCAL_PI );
}
vec2 DFGApprox( const in vec3 normal, const in vec3 viewDir, const in float roughness ) {
	float dotNV = saturate( dot( normal, viewDir ) );
	const vec4 c0 = vec4( - 1, - 0.0275, - 0.572, 0.022 );
	const vec4 c1 = vec4( 1, 0.0425, 1.04, - 0.04 );
	vec4 r = roughness * c0 + c1;
	float a004 = min( r.x * r.x, exp2( - 9.28 * dotNV ) ) * r.x + r.y;
	vec2 fab = vec2( - 1.04, 1.04 ) * a004 + r.zw;
	return fab;
}
vec3 EnvironmentBRDF( const in vec3 normal, const in vec3 viewDir, const in vec3 specularColor, const in float specularF90, const in float roughness ) {
	vec2 fab = DFGApprox( normal, viewDir, roughness );
	return specularColor * fab.x + specularF90 * fab.y;
}
#ifdef USE_IRIDESCENCE
void computeMultiscatteringIridescence( const in vec3 normal, const in vec3 viewDir, const in vec3 specularColor, const in float specularF90, const in float iridescence, const in vec3 iridescenceF0, const in float roughness, inout vec3 singleScatter, inout vec3 multiScatter ) {
#else
void computeMultiscattering( const in vec3 normal, const in vec3 viewDir, const in vec3 specularColor, const in float specularF90, const in float roughness, inout vec3 singleScatter, inout vec3 multiScatter ) {
#endif
	vec2 fab = DFGApprox( normal, viewDir, roughness );
	#ifdef USE_IRIDESCENCE
		vec3 Fr = mix( specularColor, iridescenceF0, iridescence );
	#else
		vec3 Fr = specularColor;
	#endif
	vec3 FssEss = Fr * fab.x + specularF90 * fab.y;
	float Ess = fab.x + fab.y;
	float Ems = 1.0 - Ess;
	vec3 Favg = Fr + ( 1.0 - Fr ) * 0.047619;	vec3 Fms = FssEss * Favg / ( 1.0 - Ems * Favg );
	singleScatter += FssEss;
	multiScatter += Fms * Ems;
}
#if NUM_RECT_AREA_LIGHTS > 0
	void RE_Direct_RectArea_Physical( const in RectAreaLight rectAreaLight, const in vec3 geometryPosition, const in vec3 geometryNormal, const in vec3 geometryViewDir, const in vec3 geometryClearcoatNormal, const in PhysicalMaterial material, inout ReflectedLight reflectedLight ) {
		vec3 normal = geometryNormal;
		vec3 viewDir = geometryViewDir;
		vec3 position = geometryPosition;
		vec3 lightPos = rectAreaLight.position;
		vec3 halfWidth = rectAreaLight.halfWidth;
		vec3 halfHeight = rectAreaLight.halfHeight;
		vec3 lightColor = rectAreaLight.color;
		float roughness = material.roughness;
		vec3 rectCoords[ 4 ];
		rectCoords[ 0 ] = lightPos + halfWidth - halfHeight;		rectCoords[ 1 ] = lightPos - halfWidth - halfHeight;
		rectCoords[ 2 ] = lightPos - halfWidth + halfHeight;
		rectCoords[ 3 ] = lightPos + halfWidth + halfHeight;
		vec2 uv = LTC_Uv( normal, viewDir, roughness );
		vec4 t1 = texture2D( ltc_1, uv );
		vec4 t2 = texture2D( ltc_2, uv );
		mat3 mInv = mat3(
			vec3( t1.x, 0, t1.y ),
			vec3(    0, 1,    0 ),
			vec3( t1.z, 0, t1.w )
		);
		vec3 fresnel = ( material.specularColor * t2.x + ( vec3( 1.0 ) - material.specularColor ) * t2.y );
		reflectedLight.directSpecular += lightColor * fresnel * LTC_Evaluate( normal, viewDir, position, mInv, rectCoords );
		reflectedLight.directDiffuse += lightColor * material.diffuseColor * LTC_Evaluate( normal, viewDir, position, mat3( 1.0 ), rectCoords );
	}
#endif
void RE_Direct_Physical( const in IncidentLight directLight, const in vec3 geometryPosition, const in vec3 geometryNormal, const in vec3 geometryViewDir, const in vec3 geometryClearcoatNormal, const in PhysicalMaterial material, inout ReflectedLight reflectedLight ) {
	float dotNL = saturate( dot( geometryNormal, directLight.direction ) );
	vec3 irradiance = dotNL * directLight.color;
	#ifdef USE_CLEARCOAT
		float dotNLcc = saturate( dot( geometryClearcoatNormal, directLight.direction ) );
		vec3 ccIrradiance = dotNLcc * directLight.color;
		clearcoatSpecularDirect += ccIrradiance * BRDF_GGX_Clearcoat( directLight.direction, geometryViewDir, geometryClearcoatNormal, material );
	#endif
	#ifdef USE_SHEEN
		sheenSpecularDirect += irradiance * BRDF_Sheen( directLight.direction, geometryViewDir, geometryNormal, material.sheenColor, material.sheenRoughness );
	#endif
	reflectedLight.directSpecular += irradiance * BRDF_GGX( directLight.direction, geometryViewDir, geometryNormal, material );
	reflectedLight.directDiffuse += irradiance * BRDF_Lambert( material.diffuseColor );
}
void RE_IndirectDiffuse_Physical( const in vec3 irradiance, const in vec3 geometryPosition, const in vec3 geometryNormal, const in vec3 geometryViewDir, const in vec3 geometryClearcoatNormal, const in PhysicalMaterial material, inout ReflectedLight reflectedLight ) {
	reflectedLight.indirectDiffuse += irradiance * BRDF_Lambert( material.diffuseColor );
}
void RE_IndirectSpecular_Physical( const in vec3 radiance, const in vec3 irradiance, const in vec3 clearcoatRadiance, const in vec3 geometryPosition, const in vec3 geometryNormal, const in vec3 geometryViewDir, const in vec3 geometryClearcoatNormal, const in PhysicalMaterial material, inout ReflectedLight reflectedLight) {
	#ifdef USE_CLEARCOAT
		clearcoatSpecularIndirect += clearcoatRadiance * EnvironmentBRDF( geometryClearcoatNormal, geometryViewDir, material.clearcoatF0, material.clearcoatF90, material.clearcoatRoughness );
	#endif
	#ifdef USE_SHEEN
		sheenSpecularIndirect += irradiance * material.sheenColor * IBLSheenBRDF( geometryNormal, geometryViewDir, material.sheenRoughness );
	#endif
	vec3 singleScattering = vec3( 0.0 );
	vec3 multiScattering = vec3( 0.0 );
	vec3 cosineWeightedIrradiance = irradiance * RECIPROCAL_PI;
	#ifdef USE_IRIDESCENCE
		computeMultiscatteringIridescence( geometryNormal, geometryViewDir, material.specularColor, material.specularF90, material.iridescence, material.iridescenceFresnel, material.roughness, singleScattering, multiScattering );
	#else
		computeMultiscattering( geometryNormal, geometryViewDir, material.specularColor, material.specularF90, material.roughness, singleScattering, multiScattering );
	#endif
	vec3 totalScattering = singleScattering + multiScattering;
	vec3 diffuse = material.diffuseColor * ( 1.0 - max( max( totalScattering.r, totalScattering.g ), totalScattering.b ) );
	reflectedLight.indirectSpecular += radiance * singleScattering;
	reflectedLight.indirectSpecular += multiScattering * cosineWeightedIrradiance;
	reflectedLight.indirectDiffuse += diffuse * cosineWeightedIrradiance;
}
#define RE_Direct				RE_Direct_Physical
#define RE_Direct_RectArea		RE_Direct_RectArea_Physical
#define RE_IndirectDiffuse		RE_IndirectDiffuse_Physical
#define RE_IndirectSpecular		RE_IndirectSpecular_Physical
float computeSpecularOcclusion( const in float dotNV, const in float ambientOcclusion, const in float roughness ) {
	return saturate( pow( dotNV + ambientOcclusion, exp2( - 16.0 * roughness - 1.0 ) ) - 1.0 + ambientOcclusion );
}`;
  var px = `
vec3 geometryPosition = - vViewPosition;
vec3 geometryNormal = normal;
vec3 geometryViewDir = ( isOrthographic ) ? vec3( 0, 0, 1 ) : normalize( vViewPosition );
vec3 geometryClearcoatNormal = vec3( 0.0 );
#ifdef USE_CLEARCOAT
	geometryClearcoatNormal = clearcoatNormal;
#endif
#ifdef USE_IRIDESCENCE
	float dotNVi = saturate( dot( normal, geometryViewDir ) );
	if ( material.iridescenceThickness == 0.0 ) {
		material.iridescence = 0.0;
	} else {
		material.iridescence = saturate( material.iridescence );
	}
	if ( material.iridescence > 0.0 ) {
		material.iridescenceFresnel = evalIridescence( 1.0, material.iridescenceIOR, dotNVi, material.iridescenceThickness, material.specularColor );
		material.iridescenceF0 = Schlick_to_F0( material.iridescenceFresnel, 1.0, dotNVi );
	}
#endif
IncidentLight directLight;
#if ( NUM_POINT_LIGHTS > 0 ) && defined( RE_Direct )
	PointLight pointLight;
	#if defined( USE_SHADOWMAP ) && NUM_POINT_LIGHT_SHADOWS > 0
	PointLightShadow pointLightShadow;
	#endif
	#pragma unroll_loop_start
	for ( int i = 0; i < NUM_POINT_LIGHTS; i ++ ) {
		pointLight = pointLights[ i ];
		getPointLightInfo( pointLight, geometryPosition, directLight );
		#if defined( USE_SHADOWMAP ) && ( UNROLLED_LOOP_INDEX < NUM_POINT_LIGHT_SHADOWS )
		pointLightShadow = pointLightShadows[ i ];
		directLight.color *= ( directLight.visible && receiveShadow ) ? getPointShadow( pointShadowMap[ i ], pointLightShadow.shadowMapSize, pointLightShadow.shadowIntensity, pointLightShadow.shadowBias, pointLightShadow.shadowRadius, vPointShadowCoord[ i ], pointLightShadow.shadowCameraNear, pointLightShadow.shadowCameraFar ) : 1.0;
		#endif
		RE_Direct( directLight, geometryPosition, geometryNormal, geometryViewDir, geometryClearcoatNormal, material, reflectedLight );
	}
	#pragma unroll_loop_end
#endif
#if ( NUM_SPOT_LIGHTS > 0 ) && defined( RE_Direct )
	SpotLight spotLight;
	vec4 spotColor;
	vec3 spotLightCoord;
	bool inSpotLightMap;
	#if defined( USE_SHADOWMAP ) && NUM_SPOT_LIGHT_SHADOWS > 0
	SpotLightShadow spotLightShadow;
	#endif
	#pragma unroll_loop_start
	for ( int i = 0; i < NUM_SPOT_LIGHTS; i ++ ) {
		spotLight = spotLights[ i ];
		getSpotLightInfo( spotLight, geometryPosition, directLight );
		#if ( UNROLLED_LOOP_INDEX < NUM_SPOT_LIGHT_SHADOWS_WITH_MAPS )
		#define SPOT_LIGHT_MAP_INDEX UNROLLED_LOOP_INDEX
		#elif ( UNROLLED_LOOP_INDEX < NUM_SPOT_LIGHT_SHADOWS )
		#define SPOT_LIGHT_MAP_INDEX NUM_SPOT_LIGHT_MAPS
		#else
		#define SPOT_LIGHT_MAP_INDEX ( UNROLLED_LOOP_INDEX - NUM_SPOT_LIGHT_SHADOWS + NUM_SPOT_LIGHT_SHADOWS_WITH_MAPS )
		#endif
		#if ( SPOT_LIGHT_MAP_INDEX < NUM_SPOT_LIGHT_MAPS )
			spotLightCoord = vSpotLightCoord[ i ].xyz / vSpotLightCoord[ i ].w;
			inSpotLightMap = all( lessThan( abs( spotLightCoord * 2. - 1. ), vec3( 1.0 ) ) );
			spotColor = texture2D( spotLightMap[ SPOT_LIGHT_MAP_INDEX ], spotLightCoord.xy );
			directLight.color = inSpotLightMap ? directLight.color * spotColor.rgb : directLight.color;
		#endif
		#undef SPOT_LIGHT_MAP_INDEX
		#if defined( USE_SHADOWMAP ) && ( UNROLLED_LOOP_INDEX < NUM_SPOT_LIGHT_SHADOWS )
		spotLightShadow = spotLightShadows[ i ];
		directLight.color *= ( directLight.visible && receiveShadow ) ? getShadow( spotShadowMap[ i ], spotLightShadow.shadowMapSize, spotLightShadow.shadowIntensity, spotLightShadow.shadowBias, spotLightShadow.shadowRadius, vSpotLightCoord[ i ] ) : 1.0;
		#endif
		RE_Direct( directLight, geometryPosition, geometryNormal, geometryViewDir, geometryClearcoatNormal, material, reflectedLight );
	}
	#pragma unroll_loop_end
#endif
#if ( NUM_DIR_LIGHTS > 0 ) && defined( RE_Direct )
	DirectionalLight directionalLight;
	#if defined( USE_SHADOWMAP ) && NUM_DIR_LIGHT_SHADOWS > 0
	DirectionalLightShadow directionalLightShadow;
	#endif
	#pragma unroll_loop_start
	for ( int i = 0; i < NUM_DIR_LIGHTS; i ++ ) {
		directionalLight = directionalLights[ i ];
		getDirectionalLightInfo( directionalLight, directLight );
		#if defined( USE_SHADOWMAP ) && ( UNROLLED_LOOP_INDEX < NUM_DIR_LIGHT_SHADOWS )
		directionalLightShadow = directionalLightShadows[ i ];
		directLight.color *= ( directLight.visible && receiveShadow ) ? getShadow( directionalShadowMap[ i ], directionalLightShadow.shadowMapSize, directionalLightShadow.shadowIntensity, directionalLightShadow.shadowBias, directionalLightShadow.shadowRadius, vDirectionalShadowCoord[ i ] ) : 1.0;
		#endif
		RE_Direct( directLight, geometryPosition, geometryNormal, geometryViewDir, geometryClearcoatNormal, material, reflectedLight );
	}
	#pragma unroll_loop_end
#endif
#if ( NUM_RECT_AREA_LIGHTS > 0 ) && defined( RE_Direct_RectArea )
	RectAreaLight rectAreaLight;
	#pragma unroll_loop_start
	for ( int i = 0; i < NUM_RECT_AREA_LIGHTS; i ++ ) {
		rectAreaLight = rectAreaLights[ i ];
		RE_Direct_RectArea( rectAreaLight, geometryPosition, geometryNormal, geometryViewDir, geometryClearcoatNormal, material, reflectedLight );
	}
	#pragma unroll_loop_end
#endif
#if defined( RE_IndirectDiffuse )
	vec3 iblIrradiance = vec3( 0.0 );
	vec3 irradiance = getAmbientLightIrradiance( ambientLightColor );
	#if defined( USE_LIGHT_PROBES )
		irradiance += getLightProbeIrradiance( lightProbe, geometryNormal );
	#endif
	#if ( NUM_HEMI_LIGHTS > 0 )
		#pragma unroll_loop_start
		for ( int i = 0; i < NUM_HEMI_LIGHTS; i ++ ) {
			irradiance += getHemisphereLightIrradiance( hemisphereLights[ i ], geometryNormal );
		}
		#pragma unroll_loop_end
	#endif
#endif
#if defined( RE_IndirectSpecular )
	vec3 radiance = vec3( 0.0 );
	vec3 clearcoatRadiance = vec3( 0.0 );
#endif`;
  var mx = `#if defined( RE_IndirectDiffuse )
	#ifdef USE_LIGHTMAP
		vec4 lightMapTexel = texture2D( lightMap, vLightMapUv );
		vec3 lightMapIrradiance = lightMapTexel.rgb * lightMapIntensity;
		irradiance += lightMapIrradiance;
	#endif
	#if defined( USE_ENVMAP ) && defined( STANDARD ) && defined( ENVMAP_TYPE_CUBE_UV )
		iblIrradiance += getIBLIrradiance( geometryNormal );
	#endif
#endif
#if defined( USE_ENVMAP ) && defined( RE_IndirectSpecular )
	#ifdef USE_ANISOTROPY
		radiance += getIBLAnisotropyRadiance( geometryViewDir, geometryNormal, material.roughness, material.anisotropyB, material.anisotropy );
	#else
		radiance += getIBLRadiance( geometryViewDir, geometryNormal, material.roughness );
	#endif
	#ifdef USE_CLEARCOAT
		clearcoatRadiance += getIBLRadiance( geometryViewDir, geometryClearcoatNormal, material.clearcoatRoughness );
	#endif
#endif`;
  var gx = `#if defined( RE_IndirectDiffuse )
	RE_IndirectDiffuse( irradiance, geometryPosition, geometryNormal, geometryViewDir, geometryClearcoatNormal, material, reflectedLight );
#endif
#if defined( RE_IndirectSpecular )
	RE_IndirectSpecular( radiance, iblIrradiance, clearcoatRadiance, geometryPosition, geometryNormal, geometryViewDir, geometryClearcoatNormal, material, reflectedLight );
#endif`;
  var _x = `#if defined( USE_LOGDEPTHBUF )
	gl_FragDepth = vIsPerspective == 0.0 ? gl_FragCoord.z : log2( vFragDepth ) * logDepthBufFC * 0.5;
#endif`;
  var xx = `#if defined( USE_LOGDEPTHBUF )
	uniform float logDepthBufFC;
	varying float vFragDepth;
	varying float vIsPerspective;
#endif`;
  var vx = `#ifdef USE_LOGDEPTHBUF
	varying float vFragDepth;
	varying float vIsPerspective;
#endif`;
  var yx = `#ifdef USE_LOGDEPTHBUF
	vFragDepth = 1.0 + gl_Position.w;
	vIsPerspective = float( isPerspectiveMatrix( projectionMatrix ) );
#endif`;
  var Mx = `#ifdef USE_MAP
	vec4 sampledDiffuseColor = texture2D( map, vMapUv );
	#ifdef DECODE_VIDEO_TEXTURE
		sampledDiffuseColor = sRGBTransferEOTF( sampledDiffuseColor );
	#endif
	diffuseColor *= sampledDiffuseColor;
#endif`;
  var Sx = `#ifdef USE_MAP
	uniform sampler2D map;
#endif`;
  var bx = `#if defined( USE_MAP ) || defined( USE_ALPHAMAP )
	#if defined( USE_POINTS_UV )
		vec2 uv = vUv;
	#else
		vec2 uv = ( uvTransform * vec3( gl_PointCoord.x, 1.0 - gl_PointCoord.y, 1 ) ).xy;
	#endif
#endif
#ifdef USE_MAP
	diffuseColor *= texture2D( map, uv );
#endif
#ifdef USE_ALPHAMAP
	diffuseColor.a *= texture2D( alphaMap, uv ).g;
#endif`;
  var Ex = `#if defined( USE_POINTS_UV )
	varying vec2 vUv;
#else
	#if defined( USE_MAP ) || defined( USE_ALPHAMAP )
		uniform mat3 uvTransform;
	#endif
#endif
#ifdef USE_MAP
	uniform sampler2D map;
#endif
#ifdef USE_ALPHAMAP
	uniform sampler2D alphaMap;
#endif`;
  var Tx = `float metalnessFactor = metalness;
#ifdef USE_METALNESSMAP
	vec4 texelMetalness = texture2D( metalnessMap, vMetalnessMapUv );
	metalnessFactor *= texelMetalness.b;
#endif`;
  var Ax = `#ifdef USE_METALNESSMAP
	uniform sampler2D metalnessMap;
#endif`;
  var wx = `#ifdef USE_INSTANCING_MORPH
	float morphTargetInfluences[ MORPHTARGETS_COUNT ];
	float morphTargetBaseInfluence = texelFetch( morphTexture, ivec2( 0, gl_InstanceID ), 0 ).r;
	for ( int i = 0; i < MORPHTARGETS_COUNT; i ++ ) {
		morphTargetInfluences[i] =  texelFetch( morphTexture, ivec2( i + 1, gl_InstanceID ), 0 ).r;
	}
#endif`;
  var Cx = `#if defined( USE_MORPHCOLORS )
	vColor *= morphTargetBaseInfluence;
	for ( int i = 0; i < MORPHTARGETS_COUNT; i ++ ) {
		#if defined( USE_COLOR_ALPHA )
			if ( morphTargetInfluences[ i ] != 0.0 ) vColor += getMorph( gl_VertexID, i, 2 ) * morphTargetInfluences[ i ];
		#elif defined( USE_COLOR )
			if ( morphTargetInfluences[ i ] != 0.0 ) vColor += getMorph( gl_VertexID, i, 2 ).rgb * morphTargetInfluences[ i ];
		#endif
	}
#endif`;
  var Rx = `#ifdef USE_MORPHNORMALS
	objectNormal *= morphTargetBaseInfluence;
	for ( int i = 0; i < MORPHTARGETS_COUNT; i ++ ) {
		if ( morphTargetInfluences[ i ] != 0.0 ) objectNormal += getMorph( gl_VertexID, i, 1 ).xyz * morphTargetInfluences[ i ];
	}
#endif`;
  var Ix = `#ifdef USE_MORPHTARGETS
	#ifndef USE_INSTANCING_MORPH
		uniform float morphTargetBaseInfluence;
		uniform float morphTargetInfluences[ MORPHTARGETS_COUNT ];
	#endif
	uniform sampler2DArray morphTargetsTexture;
	uniform ivec2 morphTargetsTextureSize;
	vec4 getMorph( const in int vertexIndex, const in int morphTargetIndex, const in int offset ) {
		int texelIndex = vertexIndex * MORPHTARGETS_TEXTURE_STRIDE + offset;
		int y = texelIndex / morphTargetsTextureSize.x;
		int x = texelIndex - y * morphTargetsTextureSize.x;
		ivec3 morphUV = ivec3( x, y, morphTargetIndex );
		return texelFetch( morphTargetsTexture, morphUV, 0 );
	}
#endif`;
  var Px = `#ifdef USE_MORPHTARGETS
	transformed *= morphTargetBaseInfluence;
	for ( int i = 0; i < MORPHTARGETS_COUNT; i ++ ) {
		if ( morphTargetInfluences[ i ] != 0.0 ) transformed += getMorph( gl_VertexID, i, 0 ).xyz * morphTargetInfluences[ i ];
	}
#endif`;
  var Lx = `float faceDirection = gl_FrontFacing ? 1.0 : - 1.0;
#ifdef FLAT_SHADED
	vec3 fdx = dFdx( vViewPosition );
	vec3 fdy = dFdy( vViewPosition );
	vec3 normal = normalize( cross( fdx, fdy ) );
#else
	vec3 normal = normalize( vNormal );
	#ifdef DOUBLE_SIDED
		normal *= faceDirection;
	#endif
#endif
#if defined( USE_NORMALMAP_TANGENTSPACE ) || defined( USE_CLEARCOAT_NORMALMAP ) || defined( USE_ANISOTROPY )
	#ifdef USE_TANGENT
		mat3 tbn = mat3( normalize( vTangent ), normalize( vBitangent ), normal );
	#else
		mat3 tbn = getTangentFrame( - vViewPosition, normal,
		#if defined( USE_NORMALMAP )
			vNormalMapUv
		#elif defined( USE_CLEARCOAT_NORMALMAP )
			vClearcoatNormalMapUv
		#else
			vUv
		#endif
		);
	#endif
	#if defined( DOUBLE_SIDED ) && ! defined( FLAT_SHADED )
		tbn[0] *= faceDirection;
		tbn[1] *= faceDirection;
	#endif
#endif
#ifdef USE_CLEARCOAT_NORMALMAP
	#ifdef USE_TANGENT
		mat3 tbn2 = mat3( normalize( vTangent ), normalize( vBitangent ), normal );
	#else
		mat3 tbn2 = getTangentFrame( - vViewPosition, normal, vClearcoatNormalMapUv );
	#endif
	#if defined( DOUBLE_SIDED ) && ! defined( FLAT_SHADED )
		tbn2[0] *= faceDirection;
		tbn2[1] *= faceDirection;
	#endif
#endif
vec3 nonPerturbedNormal = normal;`;
  var Dx = `#ifdef USE_NORMALMAP_OBJECTSPACE
	normal = texture2D( normalMap, vNormalMapUv ).xyz * 2.0 - 1.0;
	#ifdef FLIP_SIDED
		normal = - normal;
	#endif
	#ifdef DOUBLE_SIDED
		normal = normal * faceDirection;
	#endif
	normal = normalize( normalMatrix * normal );
#elif defined( USE_NORMALMAP_TANGENTSPACE )
	vec3 mapN = texture2D( normalMap, vNormalMapUv ).xyz * 2.0 - 1.0;
	mapN.xy *= normalScale;
	normal = normalize( tbn * mapN );
#elif defined( USE_BUMPMAP )
	normal = perturbNormalArb( - vViewPosition, normal, dHdxy_fwd(), faceDirection );
#endif`;
  var Ux = `#ifndef FLAT_SHADED
	varying vec3 vNormal;
	#ifdef USE_TANGENT
		varying vec3 vTangent;
		varying vec3 vBitangent;
	#endif
#endif`;
  var Nx = `#ifndef FLAT_SHADED
	varying vec3 vNormal;
	#ifdef USE_TANGENT
		varying vec3 vTangent;
		varying vec3 vBitangent;
	#endif
#endif`;
  var Fx = `#ifndef FLAT_SHADED
	vNormal = normalize( transformedNormal );
	#ifdef USE_TANGENT
		vTangent = normalize( transformedTangent );
		vBitangent = normalize( cross( vNormal, vTangent ) * tangent.w );
	#endif
#endif`;
  var Ox = `#ifdef USE_NORMALMAP
	uniform sampler2D normalMap;
	uniform vec2 normalScale;
#endif
#ifdef USE_NORMALMAP_OBJECTSPACE
	uniform mat3 normalMatrix;
#endif
#if ! defined ( USE_TANGENT ) && ( defined ( USE_NORMALMAP_TANGENTSPACE ) || defined ( USE_CLEARCOAT_NORMALMAP ) || defined( USE_ANISOTROPY ) )
	mat3 getTangentFrame( vec3 eye_pos, vec3 surf_norm, vec2 uv ) {
		vec3 q0 = dFdx( eye_pos.xyz );
		vec3 q1 = dFdy( eye_pos.xyz );
		vec2 st0 = dFdx( uv.st );
		vec2 st1 = dFdy( uv.st );
		vec3 N = surf_norm;
		vec3 q1perp = cross( q1, N );
		vec3 q0perp = cross( N, q0 );
		vec3 T = q1perp * st0.x + q0perp * st1.x;
		vec3 B = q1perp * st0.y + q0perp * st1.y;
		float det = max( dot( T, T ), dot( B, B ) );
		float scale = ( det == 0.0 ) ? 0.0 : inversesqrt( det );
		return mat3( T * scale, B * scale, N );
	}
#endif`;
  var Bx = `#ifdef USE_CLEARCOAT
	vec3 clearcoatNormal = nonPerturbedNormal;
#endif`;
  var zx = `#ifdef USE_CLEARCOAT_NORMALMAP
	vec3 clearcoatMapN = texture2D( clearcoatNormalMap, vClearcoatNormalMapUv ).xyz * 2.0 - 1.0;
	clearcoatMapN.xy *= clearcoatNormalScale;
	clearcoatNormal = normalize( tbn2 * clearcoatMapN );
#endif`;
  var kx = `#ifdef USE_CLEARCOATMAP
	uniform sampler2D clearcoatMap;
#endif
#ifdef USE_CLEARCOAT_NORMALMAP
	uniform sampler2D clearcoatNormalMap;
	uniform vec2 clearcoatNormalScale;
#endif
#ifdef USE_CLEARCOAT_ROUGHNESSMAP
	uniform sampler2D clearcoatRoughnessMap;
#endif`;
  var Vx = `#ifdef USE_IRIDESCENCEMAP
	uniform sampler2D iridescenceMap;
#endif
#ifdef USE_IRIDESCENCE_THICKNESSMAP
	uniform sampler2D iridescenceThicknessMap;
#endif`;
  var Hx = `#ifdef OPAQUE
diffuseColor.a = 1.0;
#endif
#ifdef USE_TRANSMISSION
diffuseColor.a *= material.transmissionAlpha;
#endif
gl_FragColor = vec4( outgoingLight, diffuseColor.a );`;
  var Gx = `vec3 packNormalToRGB( const in vec3 normal ) {
	return normalize( normal ) * 0.5 + 0.5;
}
vec3 unpackRGBToNormal( const in vec3 rgb ) {
	return 2.0 * rgb.xyz - 1.0;
}
const float PackUpscale = 256. / 255.;const float UnpackDownscale = 255. / 256.;const float ShiftRight8 = 1. / 256.;
const float Inv255 = 1. / 255.;
const vec4 PackFactors = vec4( 1.0, 256.0, 256.0 * 256.0, 256.0 * 256.0 * 256.0 );
const vec2 UnpackFactors2 = vec2( UnpackDownscale, 1.0 / PackFactors.g );
const vec3 UnpackFactors3 = vec3( UnpackDownscale / PackFactors.rg, 1.0 / PackFactors.b );
const vec4 UnpackFactors4 = vec4( UnpackDownscale / PackFactors.rgb, 1.0 / PackFactors.a );
vec4 packDepthToRGBA( const in float v ) {
	if( v <= 0.0 )
		return vec4( 0., 0., 0., 0. );
	if( v >= 1.0 )
		return vec4( 1., 1., 1., 1. );
	float vuf;
	float af = modf( v * PackFactors.a, vuf );
	float bf = modf( vuf * ShiftRight8, vuf );
	float gf = modf( vuf * ShiftRight8, vuf );
	return vec4( vuf * Inv255, gf * PackUpscale, bf * PackUpscale, af );
}
vec3 packDepthToRGB( const in float v ) {
	if( v <= 0.0 )
		return vec3( 0., 0., 0. );
	if( v >= 1.0 )
		return vec3( 1., 1., 1. );
	float vuf;
	float bf = modf( v * PackFactors.b, vuf );
	float gf = modf( vuf * ShiftRight8, vuf );
	return vec3( vuf * Inv255, gf * PackUpscale, bf );
}
vec2 packDepthToRG( const in float v ) {
	if( v <= 0.0 )
		return vec2( 0., 0. );
	if( v >= 1.0 )
		return vec2( 1., 1. );
	float vuf;
	float gf = modf( v * 256., vuf );
	return vec2( vuf * Inv255, gf );
}
float unpackRGBAToDepth( const in vec4 v ) {
	return dot( v, UnpackFactors4 );
}
float unpackRGBToDepth( const in vec3 v ) {
	return dot( v, UnpackFactors3 );
}
float unpackRGToDepth( const in vec2 v ) {
	return v.r * UnpackFactors2.r + v.g * UnpackFactors2.g;
}
vec4 pack2HalfToRGBA( const in vec2 v ) {
	vec4 r = vec4( v.x, fract( v.x * 255.0 ), v.y, fract( v.y * 255.0 ) );
	return vec4( r.x - r.y / 255.0, r.y, r.z - r.w / 255.0, r.w );
}
vec2 unpackRGBATo2Half( const in vec4 v ) {
	return vec2( v.x + ( v.y / 255.0 ), v.z + ( v.w / 255.0 ) );
}
float viewZToOrthographicDepth( const in float viewZ, const in float near, const in float far ) {
	return ( viewZ + near ) / ( near - far );
}
float orthographicDepthToViewZ( const in float depth, const in float near, const in float far ) {
	return depth * ( near - far ) - near;
}
float viewZToPerspectiveDepth( const in float viewZ, const in float near, const in float far ) {
	return ( ( near + viewZ ) * far ) / ( ( far - near ) * viewZ );
}
float perspectiveDepthToViewZ( const in float depth, const in float near, const in float far ) {
	return ( near * far ) / ( ( far - near ) * depth - far );
}`;
  var Wx = `#ifdef PREMULTIPLIED_ALPHA
	gl_FragColor.rgb *= gl_FragColor.a;
#endif`;
  var Xx = `vec4 mvPosition = vec4( transformed, 1.0 );
#ifdef USE_BATCHING
	mvPosition = batchingMatrix * mvPosition;
#endif
#ifdef USE_INSTANCING
	mvPosition = instanceMatrix * mvPosition;
#endif
mvPosition = modelViewMatrix * mvPosition;
gl_Position = projectionMatrix * mvPosition;`;
  var qx = `#ifdef DITHERING
	gl_FragColor.rgb = dithering( gl_FragColor.rgb );
#endif`;
  var Yx = `#ifdef DITHERING
	vec3 dithering( vec3 color ) {
		float grid_position = rand( gl_FragCoord.xy );
		vec3 dither_shift_RGB = vec3( 0.25 / 255.0, -0.25 / 255.0, 0.25 / 255.0 );
		dither_shift_RGB = mix( 2.0 * dither_shift_RGB, -2.0 * dither_shift_RGB, grid_position );
		return color + dither_shift_RGB;
	}
#endif`;
  var Zx = `float roughnessFactor = roughness;
#ifdef USE_ROUGHNESSMAP
	vec4 texelRoughness = texture2D( roughnessMap, vRoughnessMapUv );
	roughnessFactor *= texelRoughness.g;
#endif`;
  var Jx = `#ifdef USE_ROUGHNESSMAP
	uniform sampler2D roughnessMap;
#endif`;
  var $x = `#if NUM_SPOT_LIGHT_COORDS > 0
	varying vec4 vSpotLightCoord[ NUM_SPOT_LIGHT_COORDS ];
#endif
#if NUM_SPOT_LIGHT_MAPS > 0
	uniform sampler2D spotLightMap[ NUM_SPOT_LIGHT_MAPS ];
#endif
#ifdef USE_SHADOWMAP
	#if NUM_DIR_LIGHT_SHADOWS > 0
		uniform sampler2D directionalShadowMap[ NUM_DIR_LIGHT_SHADOWS ];
		varying vec4 vDirectionalShadowCoord[ NUM_DIR_LIGHT_SHADOWS ];
		struct DirectionalLightShadow {
			float shadowIntensity;
			float shadowBias;
			float shadowNormalBias;
			float shadowRadius;
			vec2 shadowMapSize;
		};
		uniform DirectionalLightShadow directionalLightShadows[ NUM_DIR_LIGHT_SHADOWS ];
	#endif
	#if NUM_SPOT_LIGHT_SHADOWS > 0
		uniform sampler2D spotShadowMap[ NUM_SPOT_LIGHT_SHADOWS ];
		struct SpotLightShadow {
			float shadowIntensity;
			float shadowBias;
			float shadowNormalBias;
			float shadowRadius;
			vec2 shadowMapSize;
		};
		uniform SpotLightShadow spotLightShadows[ NUM_SPOT_LIGHT_SHADOWS ];
	#endif
	#if NUM_POINT_LIGHT_SHADOWS > 0
		uniform sampler2D pointShadowMap[ NUM_POINT_LIGHT_SHADOWS ];
		varying vec4 vPointShadowCoord[ NUM_POINT_LIGHT_SHADOWS ];
		struct PointLightShadow {
			float shadowIntensity;
			float shadowBias;
			float shadowNormalBias;
			float shadowRadius;
			vec2 shadowMapSize;
			float shadowCameraNear;
			float shadowCameraFar;
		};
		uniform PointLightShadow pointLightShadows[ NUM_POINT_LIGHT_SHADOWS ];
	#endif
	float texture2DCompare( sampler2D depths, vec2 uv, float compare ) {
		return step( compare, unpackRGBAToDepth( texture2D( depths, uv ) ) );
	}
	vec2 texture2DDistribution( sampler2D shadow, vec2 uv ) {
		return unpackRGBATo2Half( texture2D( shadow, uv ) );
	}
	float VSMShadow (sampler2D shadow, vec2 uv, float compare ){
		float occlusion = 1.0;
		vec2 distribution = texture2DDistribution( shadow, uv );
		float hard_shadow = step( compare , distribution.x );
		if (hard_shadow != 1.0 ) {
			float distance = compare - distribution.x ;
			float variance = max( 0.00000, distribution.y * distribution.y );
			float softness_probability = variance / (variance + distance * distance );			softness_probability = clamp( ( softness_probability - 0.3 ) / ( 0.95 - 0.3 ), 0.0, 1.0 );			occlusion = clamp( max( hard_shadow, softness_probability ), 0.0, 1.0 );
		}
		return occlusion;
	}
	float getShadow( sampler2D shadowMap, vec2 shadowMapSize, float shadowIntensity, float shadowBias, float shadowRadius, vec4 shadowCoord ) {
		float shadow = 1.0;
		shadowCoord.xyz /= shadowCoord.w;
		shadowCoord.z += shadowBias;
		bool inFrustum = shadowCoord.x >= 0.0 && shadowCoord.x <= 1.0 && shadowCoord.y >= 0.0 && shadowCoord.y <= 1.0;
		bool frustumTest = inFrustum && shadowCoord.z <= 1.0;
		if ( frustumTest ) {
		#if defined( SHADOWMAP_TYPE_PCF )
			vec2 texelSize = vec2( 1.0 ) / shadowMapSize;
			float dx0 = - texelSize.x * shadowRadius;
			float dy0 = - texelSize.y * shadowRadius;
			float dx1 = + texelSize.x * shadowRadius;
			float dy1 = + texelSize.y * shadowRadius;
			float dx2 = dx0 / 2.0;
			float dy2 = dy0 / 2.0;
			float dx3 = dx1 / 2.0;
			float dy3 = dy1 / 2.0;
			shadow = (
				texture2DCompare( shadowMap, shadowCoord.xy + vec2( dx0, dy0 ), shadowCoord.z ) +
				texture2DCompare( shadowMap, shadowCoord.xy + vec2( 0.0, dy0 ), shadowCoord.z ) +
				texture2DCompare( shadowMap, shadowCoord.xy + vec2( dx1, dy0 ), shadowCoord.z ) +
				texture2DCompare( shadowMap, shadowCoord.xy + vec2( dx2, dy2 ), shadowCoord.z ) +
				texture2DCompare( shadowMap, shadowCoord.xy + vec2( 0.0, dy2 ), shadowCoord.z ) +
				texture2DCompare( shadowMap, shadowCoord.xy + vec2( dx3, dy2 ), shadowCoord.z ) +
				texture2DCompare( shadowMap, shadowCoord.xy + vec2( dx0, 0.0 ), shadowCoord.z ) +
				texture2DCompare( shadowMap, shadowCoord.xy + vec2( dx2, 0.0 ), shadowCoord.z ) +
				texture2DCompare( shadowMap, shadowCoord.xy, shadowCoord.z ) +
				texture2DCompare( shadowMap, shadowCoord.xy + vec2( dx3, 0.0 ), shadowCoord.z ) +
				texture2DCompare( shadowMap, shadowCoord.xy + vec2( dx1, 0.0 ), shadowCoord.z ) +
				texture2DCompare( shadowMap, shadowCoord.xy + vec2( dx2, dy3 ), shadowCoord.z ) +
				texture2DCompare( shadowMap, shadowCoord.xy + vec2( 0.0, dy3 ), shadowCoord.z ) +
				texture2DCompare( shadowMap, shadowCoord.xy + vec2( dx3, dy3 ), shadowCoord.z ) +
				texture2DCompare( shadowMap, shadowCoord.xy + vec2( dx0, dy1 ), shadowCoord.z ) +
				texture2DCompare( shadowMap, shadowCoord.xy + vec2( 0.0, dy1 ), shadowCoord.z ) +
				texture2DCompare( shadowMap, shadowCoord.xy + vec2( dx1, dy1 ), shadowCoord.z )
			) * ( 1.0 / 17.0 );
		#elif defined( SHADOWMAP_TYPE_PCF_SOFT )
			vec2 texelSize = vec2( 1.0 ) / shadowMapSize;
			float dx = texelSize.x;
			float dy = texelSize.y;
			vec2 uv = shadowCoord.xy;
			vec2 f = fract( uv * shadowMapSize + 0.5 );
			uv -= f * texelSize;
			shadow = (
				texture2DCompare( shadowMap, uv, shadowCoord.z ) +
				texture2DCompare( shadowMap, uv + vec2( dx, 0.0 ), shadowCoord.z ) +
				texture2DCompare( shadowMap, uv + vec2( 0.0, dy ), shadowCoord.z ) +
				texture2DCompare( shadowMap, uv + texelSize, shadowCoord.z ) +
				mix( texture2DCompare( shadowMap, uv + vec2( -dx, 0.0 ), shadowCoord.z ),
					 texture2DCompare( shadowMap, uv + vec2( 2.0 * dx, 0.0 ), shadowCoord.z ),
					 f.x ) +
				mix( texture2DCompare( shadowMap, uv + vec2( -dx, dy ), shadowCoord.z ),
					 texture2DCompare( shadowMap, uv + vec2( 2.0 * dx, dy ), shadowCoord.z ),
					 f.x ) +
				mix( texture2DCompare( shadowMap, uv + vec2( 0.0, -dy ), shadowCoord.z ),
					 texture2DCompare( shadowMap, uv + vec2( 0.0, 2.0 * dy ), shadowCoord.z ),
					 f.y ) +
				mix( texture2DCompare( shadowMap, uv + vec2( dx, -dy ), shadowCoord.z ),
					 texture2DCompare( shadowMap, uv + vec2( dx, 2.0 * dy ), shadowCoord.z ),
					 f.y ) +
				mix( mix( texture2DCompare( shadowMap, uv + vec2( -dx, -dy ), shadowCoord.z ),
						  texture2DCompare( shadowMap, uv + vec2( 2.0 * dx, -dy ), shadowCoord.z ),
						  f.x ),
					 mix( texture2DCompare( shadowMap, uv + vec2( -dx, 2.0 * dy ), shadowCoord.z ),
						  texture2DCompare( shadowMap, uv + vec2( 2.0 * dx, 2.0 * dy ), shadowCoord.z ),
						  f.x ),
					 f.y )
			) * ( 1.0 / 9.0 );
		#elif defined( SHADOWMAP_TYPE_VSM )
			shadow = VSMShadow( shadowMap, shadowCoord.xy, shadowCoord.z );
		#else
			shadow = texture2DCompare( shadowMap, shadowCoord.xy, shadowCoord.z );
		#endif
		}
		return mix( 1.0, shadow, shadowIntensity );
	}
	vec2 cubeToUV( vec3 v, float texelSizeY ) {
		vec3 absV = abs( v );
		float scaleToCube = 1.0 / max( absV.x, max( absV.y, absV.z ) );
		absV *= scaleToCube;
		v *= scaleToCube * ( 1.0 - 2.0 * texelSizeY );
		vec2 planar = v.xy;
		float almostATexel = 1.5 * texelSizeY;
		float almostOne = 1.0 - almostATexel;
		if ( absV.z >= almostOne ) {
			if ( v.z > 0.0 )
				planar.x = 4.0 - v.x;
		} else if ( absV.x >= almostOne ) {
			float signX = sign( v.x );
			planar.x = v.z * signX + 2.0 * signX;
		} else if ( absV.y >= almostOne ) {
			float signY = sign( v.y );
			planar.x = v.x + 2.0 * signY + 2.0;
			planar.y = v.z * signY - 2.0;
		}
		return vec2( 0.125, 0.25 ) * planar + vec2( 0.375, 0.75 );
	}
	float getPointShadow( sampler2D shadowMap, vec2 shadowMapSize, float shadowIntensity, float shadowBias, float shadowRadius, vec4 shadowCoord, float shadowCameraNear, float shadowCameraFar ) {
		float shadow = 1.0;
		vec3 lightToPosition = shadowCoord.xyz;
		
		float lightToPositionLength = length( lightToPosition );
		if ( lightToPositionLength - shadowCameraFar <= 0.0 && lightToPositionLength - shadowCameraNear >= 0.0 ) {
			float dp = ( lightToPositionLength - shadowCameraNear ) / ( shadowCameraFar - shadowCameraNear );			dp += shadowBias;
			vec3 bd3D = normalize( lightToPosition );
			vec2 texelSize = vec2( 1.0 ) / ( shadowMapSize * vec2( 4.0, 2.0 ) );
			#if defined( SHADOWMAP_TYPE_PCF ) || defined( SHADOWMAP_TYPE_PCF_SOFT ) || defined( SHADOWMAP_TYPE_VSM )
				vec2 offset = vec2( - 1, 1 ) * shadowRadius * texelSize.y;
				shadow = (
					texture2DCompare( shadowMap, cubeToUV( bd3D + offset.xyy, texelSize.y ), dp ) +
					texture2DCompare( shadowMap, cubeToUV( bd3D + offset.yyy, texelSize.y ), dp ) +
					texture2DCompare( shadowMap, cubeToUV( bd3D + offset.xyx, texelSize.y ), dp ) +
					texture2DCompare( shadowMap, cubeToUV( bd3D + offset.yyx, texelSize.y ), dp ) +
					texture2DCompare( shadowMap, cubeToUV( bd3D, texelSize.y ), dp ) +
					texture2DCompare( shadowMap, cubeToUV( bd3D + offset.xxy, texelSize.y ), dp ) +
					texture2DCompare( shadowMap, cubeToUV( bd3D + offset.yxy, texelSize.y ), dp ) +
					texture2DCompare( shadowMap, cubeToUV( bd3D + offset.xxx, texelSize.y ), dp ) +
					texture2DCompare( shadowMap, cubeToUV( bd3D + offset.yxx, texelSize.y ), dp )
				) * ( 1.0 / 9.0 );
			#else
				shadow = texture2DCompare( shadowMap, cubeToUV( bd3D, texelSize.y ), dp );
			#endif
		}
		return mix( 1.0, shadow, shadowIntensity );
	}
#endif`;
  var Kx = `#if NUM_SPOT_LIGHT_COORDS > 0
	uniform mat4 spotLightMatrix[ NUM_SPOT_LIGHT_COORDS ];
	varying vec4 vSpotLightCoord[ NUM_SPOT_LIGHT_COORDS ];
#endif
#ifdef USE_SHADOWMAP
	#if NUM_DIR_LIGHT_SHADOWS > 0
		uniform mat4 directionalShadowMatrix[ NUM_DIR_LIGHT_SHADOWS ];
		varying vec4 vDirectionalShadowCoord[ NUM_DIR_LIGHT_SHADOWS ];
		struct DirectionalLightShadow {
			float shadowIntensity;
			float shadowBias;
			float shadowNormalBias;
			float shadowRadius;
			vec2 shadowMapSize;
		};
		uniform DirectionalLightShadow directionalLightShadows[ NUM_DIR_LIGHT_SHADOWS ];
	#endif
	#if NUM_SPOT_LIGHT_SHADOWS > 0
		struct SpotLightShadow {
			float shadowIntensity;
			float shadowBias;
			float shadowNormalBias;
			float shadowRadius;
			vec2 shadowMapSize;
		};
		uniform SpotLightShadow spotLightShadows[ NUM_SPOT_LIGHT_SHADOWS ];
	#endif
	#if NUM_POINT_LIGHT_SHADOWS > 0
		uniform mat4 pointShadowMatrix[ NUM_POINT_LIGHT_SHADOWS ];
		varying vec4 vPointShadowCoord[ NUM_POINT_LIGHT_SHADOWS ];
		struct PointLightShadow {
			float shadowIntensity;
			float shadowBias;
			float shadowNormalBias;
			float shadowRadius;
			vec2 shadowMapSize;
			float shadowCameraNear;
			float shadowCameraFar;
		};
		uniform PointLightShadow pointLightShadows[ NUM_POINT_LIGHT_SHADOWS ];
	#endif
#endif`;
  var Qx = `#if ( defined( USE_SHADOWMAP ) && ( NUM_DIR_LIGHT_SHADOWS > 0 || NUM_POINT_LIGHT_SHADOWS > 0 ) ) || ( NUM_SPOT_LIGHT_COORDS > 0 )
	vec3 shadowWorldNormal = inverseTransformDirection( transformedNormal, viewMatrix );
	vec4 shadowWorldPosition;
#endif
#if defined( USE_SHADOWMAP )
	#if NUM_DIR_LIGHT_SHADOWS > 0
		#pragma unroll_loop_start
		for ( int i = 0; i < NUM_DIR_LIGHT_SHADOWS; i ++ ) {
			shadowWorldPosition = worldPosition + vec4( shadowWorldNormal * directionalLightShadows[ i ].shadowNormalBias, 0 );
			vDirectionalShadowCoord[ i ] = directionalShadowMatrix[ i ] * shadowWorldPosition;
		}
		#pragma unroll_loop_end
	#endif
	#if NUM_POINT_LIGHT_SHADOWS > 0
		#pragma unroll_loop_start
		for ( int i = 0; i < NUM_POINT_LIGHT_SHADOWS; i ++ ) {
			shadowWorldPosition = worldPosition + vec4( shadowWorldNormal * pointLightShadows[ i ].shadowNormalBias, 0 );
			vPointShadowCoord[ i ] = pointShadowMatrix[ i ] * shadowWorldPosition;
		}
		#pragma unroll_loop_end
	#endif
#endif
#if NUM_SPOT_LIGHT_COORDS > 0
	#pragma unroll_loop_start
	for ( int i = 0; i < NUM_SPOT_LIGHT_COORDS; i ++ ) {
		shadowWorldPosition = worldPosition;
		#if ( defined( USE_SHADOWMAP ) && UNROLLED_LOOP_INDEX < NUM_SPOT_LIGHT_SHADOWS )
			shadowWorldPosition.xyz += shadowWorldNormal * spotLightShadows[ i ].shadowNormalBias;
		#endif
		vSpotLightCoord[ i ] = spotLightMatrix[ i ] * shadowWorldPosition;
	}
	#pragma unroll_loop_end
#endif`;
  var jx = `float getShadowMask() {
	float shadow = 1.0;
	#ifdef USE_SHADOWMAP
	#if NUM_DIR_LIGHT_SHADOWS > 0
	DirectionalLightShadow directionalLight;
	#pragma unroll_loop_start
	for ( int i = 0; i < NUM_DIR_LIGHT_SHADOWS; i ++ ) {
		directionalLight = directionalLightShadows[ i ];
		shadow *= receiveShadow ? getShadow( directionalShadowMap[ i ], directionalLight.shadowMapSize, directionalLight.shadowIntensity, directionalLight.shadowBias, directionalLight.shadowRadius, vDirectionalShadowCoord[ i ] ) : 1.0;
	}
	#pragma unroll_loop_end
	#endif
	#if NUM_SPOT_LIGHT_SHADOWS > 0
	SpotLightShadow spotLight;
	#pragma unroll_loop_start
	for ( int i = 0; i < NUM_SPOT_LIGHT_SHADOWS; i ++ ) {
		spotLight = spotLightShadows[ i ];
		shadow *= receiveShadow ? getShadow( spotShadowMap[ i ], spotLight.shadowMapSize, spotLight.shadowIntensity, spotLight.shadowBias, spotLight.shadowRadius, vSpotLightCoord[ i ] ) : 1.0;
	}
	#pragma unroll_loop_end
	#endif
	#if NUM_POINT_LIGHT_SHADOWS > 0
	PointLightShadow pointLight;
	#pragma unroll_loop_start
	for ( int i = 0; i < NUM_POINT_LIGHT_SHADOWS; i ++ ) {
		pointLight = pointLightShadows[ i ];
		shadow *= receiveShadow ? getPointShadow( pointShadowMap[ i ], pointLight.shadowMapSize, pointLight.shadowIntensity, pointLight.shadowBias, pointLight.shadowRadius, vPointShadowCoord[ i ], pointLight.shadowCameraNear, pointLight.shadowCameraFar ) : 1.0;
	}
	#pragma unroll_loop_end
	#endif
	#endif
	return shadow;
}`;
  var t0 = `#ifdef USE_SKINNING
	mat4 boneMatX = getBoneMatrix( skinIndex.x );
	mat4 boneMatY = getBoneMatrix( skinIndex.y );
	mat4 boneMatZ = getBoneMatrix( skinIndex.z );
	mat4 boneMatW = getBoneMatrix( skinIndex.w );
#endif`;
  var e0 = `#ifdef USE_SKINNING
	uniform mat4 bindMatrix;
	uniform mat4 bindMatrixInverse;
	uniform highp sampler2D boneTexture;
	mat4 getBoneMatrix( const in float i ) {
		int size = textureSize( boneTexture, 0 ).x;
		int j = int( i ) * 4;
		int x = j % size;
		int y = j / size;
		vec4 v1 = texelFetch( boneTexture, ivec2( x, y ), 0 );
		vec4 v2 = texelFetch( boneTexture, ivec2( x + 1, y ), 0 );
		vec4 v3 = texelFetch( boneTexture, ivec2( x + 2, y ), 0 );
		vec4 v4 = texelFetch( boneTexture, ivec2( x + 3, y ), 0 );
		return mat4( v1, v2, v3, v4 );
	}
#endif`;
  var n0 = `#ifdef USE_SKINNING
	vec4 skinVertex = bindMatrix * vec4( transformed, 1.0 );
	vec4 skinned = vec4( 0.0 );
	skinned += boneMatX * skinVertex * skinWeight.x;
	skinned += boneMatY * skinVertex * skinWeight.y;
	skinned += boneMatZ * skinVertex * skinWeight.z;
	skinned += boneMatW * skinVertex * skinWeight.w;
	transformed = ( bindMatrixInverse * skinned ).xyz;
#endif`;
  var i0 = `#ifdef USE_SKINNING
	mat4 skinMatrix = mat4( 0.0 );
	skinMatrix += skinWeight.x * boneMatX;
	skinMatrix += skinWeight.y * boneMatY;
	skinMatrix += skinWeight.z * boneMatZ;
	skinMatrix += skinWeight.w * boneMatW;
	skinMatrix = bindMatrixInverse * skinMatrix * bindMatrix;
	objectNormal = vec4( skinMatrix * vec4( objectNormal, 0.0 ) ).xyz;
	#ifdef USE_TANGENT
		objectTangent = vec4( skinMatrix * vec4( objectTangent, 0.0 ) ).xyz;
	#endif
#endif`;
  var s0 = `float specularStrength;
#ifdef USE_SPECULARMAP
	vec4 texelSpecular = texture2D( specularMap, vSpecularMapUv );
	specularStrength = texelSpecular.r;
#else
	specularStrength = 1.0;
#endif`;
  var r0 = `#ifdef USE_SPECULARMAP
	uniform sampler2D specularMap;
#endif`;
  var a0 = `#if defined( TONE_MAPPING )
	gl_FragColor.rgb = toneMapping( gl_FragColor.rgb );
#endif`;
  var o0 = `#ifndef saturate
#define saturate( a ) clamp( a, 0.0, 1.0 )
#endif
uniform float toneMappingExposure;
vec3 LinearToneMapping( vec3 color ) {
	return saturate( toneMappingExposure * color );
}
vec3 ReinhardToneMapping( vec3 color ) {
	color *= toneMappingExposure;
	return saturate( color / ( vec3( 1.0 ) + color ) );
}
vec3 CineonToneMapping( vec3 color ) {
	color *= toneMappingExposure;
	color = max( vec3( 0.0 ), color - 0.004 );
	return pow( ( color * ( 6.2 * color + 0.5 ) ) / ( color * ( 6.2 * color + 1.7 ) + 0.06 ), vec3( 2.2 ) );
}
vec3 RRTAndODTFit( vec3 v ) {
	vec3 a = v * ( v + 0.0245786 ) - 0.000090537;
	vec3 b = v * ( 0.983729 * v + 0.4329510 ) + 0.238081;
	return a / b;
}
vec3 ACESFilmicToneMapping( vec3 color ) {
	const mat3 ACESInputMat = mat3(
		vec3( 0.59719, 0.07600, 0.02840 ),		vec3( 0.35458, 0.90834, 0.13383 ),
		vec3( 0.04823, 0.01566, 0.83777 )
	);
	const mat3 ACESOutputMat = mat3(
		vec3(  1.60475, -0.10208, -0.00327 ),		vec3( -0.53108,  1.10813, -0.07276 ),
		vec3( -0.07367, -0.00605,  1.07602 )
	);
	color *= toneMappingExposure / 0.6;
	color = ACESInputMat * color;
	color = RRTAndODTFit( color );
	color = ACESOutputMat * color;
	return saturate( color );
}
const mat3 LINEAR_REC2020_TO_LINEAR_SRGB = mat3(
	vec3( 1.6605, - 0.1246, - 0.0182 ),
	vec3( - 0.5876, 1.1329, - 0.1006 ),
	vec3( - 0.0728, - 0.0083, 1.1187 )
);
const mat3 LINEAR_SRGB_TO_LINEAR_REC2020 = mat3(
	vec3( 0.6274, 0.0691, 0.0164 ),
	vec3( 0.3293, 0.9195, 0.0880 ),
	vec3( 0.0433, 0.0113, 0.8956 )
);
vec3 agxDefaultContrastApprox( vec3 x ) {
	vec3 x2 = x * x;
	vec3 x4 = x2 * x2;
	return + 15.5 * x4 * x2
		- 40.14 * x4 * x
		+ 31.96 * x4
		- 6.868 * x2 * x
		+ 0.4298 * x2
		+ 0.1191 * x
		- 0.00232;
}
vec3 AgXToneMapping( vec3 color ) {
	const mat3 AgXInsetMatrix = mat3(
		vec3( 0.856627153315983, 0.137318972929847, 0.11189821299995 ),
		vec3( 0.0951212405381588, 0.761241990602591, 0.0767994186031903 ),
		vec3( 0.0482516061458583, 0.101439036467562, 0.811302368396859 )
	);
	const mat3 AgXOutsetMatrix = mat3(
		vec3( 1.1271005818144368, - 0.1413297634984383, - 0.14132976349843826 ),
		vec3( - 0.11060664309660323, 1.157823702216272, - 0.11060664309660294 ),
		vec3( - 0.016493938717834573, - 0.016493938717834257, 1.2519364065950405 )
	);
	const float AgxMinEv = - 12.47393;	const float AgxMaxEv = 4.026069;
	color *= toneMappingExposure;
	color = LINEAR_SRGB_TO_LINEAR_REC2020 * color;
	color = AgXInsetMatrix * color;
	color = max( color, 1e-10 );	color = log2( color );
	color = ( color - AgxMinEv ) / ( AgxMaxEv - AgxMinEv );
	color = clamp( color, 0.0, 1.0 );
	color = agxDefaultContrastApprox( color );
	color = AgXOutsetMatrix * color;
	color = pow( max( vec3( 0.0 ), color ), vec3( 2.2 ) );
	color = LINEAR_REC2020_TO_LINEAR_SRGB * color;
	color = clamp( color, 0.0, 1.0 );
	return color;
}
vec3 NeutralToneMapping( vec3 color ) {
	const float StartCompression = 0.8 - 0.04;
	const float Desaturation = 0.15;
	color *= toneMappingExposure;
	float x = min( color.r, min( color.g, color.b ) );
	float offset = x < 0.08 ? x - 6.25 * x * x : 0.04;
	color -= offset;
	float peak = max( color.r, max( color.g, color.b ) );
	if ( peak < StartCompression ) return color;
	float d = 1. - StartCompression;
	float newPeak = 1. - d * d / ( peak + d - StartCompression );
	color *= newPeak / peak;
	float g = 1. - 1. / ( Desaturation * ( peak - newPeak ) + 1. );
	return mix( color, vec3( newPeak ), g );
}
vec3 CustomToneMapping( vec3 color ) { return color; }`;
  var l0 = `#ifdef USE_TRANSMISSION
	material.transmission = transmission;
	material.transmissionAlpha = 1.0;
	material.thickness = thickness;
	material.attenuationDistance = attenuationDistance;
	material.attenuationColor = attenuationColor;
	#ifdef USE_TRANSMISSIONMAP
		material.transmission *= texture2D( transmissionMap, vTransmissionMapUv ).r;
	#endif
	#ifdef USE_THICKNESSMAP
		material.thickness *= texture2D( thicknessMap, vThicknessMapUv ).g;
	#endif
	vec3 pos = vWorldPosition;
	vec3 v = normalize( cameraPosition - pos );
	vec3 n = inverseTransformDirection( normal, viewMatrix );
	vec4 transmitted = getIBLVolumeRefraction(
		n, v, material.roughness, material.diffuseColor, material.specularColor, material.specularF90,
		pos, modelMatrix, viewMatrix, projectionMatrix, material.dispersion, material.ior, material.thickness,
		material.attenuationColor, material.attenuationDistance );
	material.transmissionAlpha = mix( material.transmissionAlpha, transmitted.a, material.transmission );
	totalDiffuse = mix( totalDiffuse, transmitted.rgb, material.transmission );
#endif`;
  var c0 = `#ifdef USE_TRANSMISSION
	uniform float transmission;
	uniform float thickness;
	uniform float attenuationDistance;
	uniform vec3 attenuationColor;
	#ifdef USE_TRANSMISSIONMAP
		uniform sampler2D transmissionMap;
	#endif
	#ifdef USE_THICKNESSMAP
		uniform sampler2D thicknessMap;
	#endif
	uniform vec2 transmissionSamplerSize;
	uniform sampler2D transmissionSamplerMap;
	uniform mat4 modelMatrix;
	uniform mat4 projectionMatrix;
	varying vec3 vWorldPosition;
	float w0( float a ) {
		return ( 1.0 / 6.0 ) * ( a * ( a * ( - a + 3.0 ) - 3.0 ) + 1.0 );
	}
	float w1( float a ) {
		return ( 1.0 / 6.0 ) * ( a *  a * ( 3.0 * a - 6.0 ) + 4.0 );
	}
	float w2( float a ){
		return ( 1.0 / 6.0 ) * ( a * ( a * ( - 3.0 * a + 3.0 ) + 3.0 ) + 1.0 );
	}
	float w3( float a ) {
		return ( 1.0 / 6.0 ) * ( a * a * a );
	}
	float g0( float a ) {
		return w0( a ) + w1( a );
	}
	float g1( float a ) {
		return w2( a ) + w3( a );
	}
	float h0( float a ) {
		return - 1.0 + w1( a ) / ( w0( a ) + w1( a ) );
	}
	float h1( float a ) {
		return 1.0 + w3( a ) / ( w2( a ) + w3( a ) );
	}
	vec4 bicubic( sampler2D tex, vec2 uv, vec4 texelSize, float lod ) {
		uv = uv * texelSize.zw + 0.5;
		vec2 iuv = floor( uv );
		vec2 fuv = fract( uv );
		float g0x = g0( fuv.x );
		float g1x = g1( fuv.x );
		float h0x = h0( fuv.x );
		float h1x = h1( fuv.x );
		float h0y = h0( fuv.y );
		float h1y = h1( fuv.y );
		vec2 p0 = ( vec2( iuv.x + h0x, iuv.y + h0y ) - 0.5 ) * texelSize.xy;
		vec2 p1 = ( vec2( iuv.x + h1x, iuv.y + h0y ) - 0.5 ) * texelSize.xy;
		vec2 p2 = ( vec2( iuv.x + h0x, iuv.y + h1y ) - 0.5 ) * texelSize.xy;
		vec2 p3 = ( vec2( iuv.x + h1x, iuv.y + h1y ) - 0.5 ) * texelSize.xy;
		return g0( fuv.y ) * ( g0x * textureLod( tex, p0, lod ) + g1x * textureLod( tex, p1, lod ) ) +
			g1( fuv.y ) * ( g0x * textureLod( tex, p2, lod ) + g1x * textureLod( tex, p3, lod ) );
	}
	vec4 textureBicubic( sampler2D sampler, vec2 uv, float lod ) {
		vec2 fLodSize = vec2( textureSize( sampler, int( lod ) ) );
		vec2 cLodSize = vec2( textureSize( sampler, int( lod + 1.0 ) ) );
		vec2 fLodSizeInv = 1.0 / fLodSize;
		vec2 cLodSizeInv = 1.0 / cLodSize;
		vec4 fSample = bicubic( sampler, uv, vec4( fLodSizeInv, fLodSize ), floor( lod ) );
		vec4 cSample = bicubic( sampler, uv, vec4( cLodSizeInv, cLodSize ), ceil( lod ) );
		return mix( fSample, cSample, fract( lod ) );
	}
	vec3 getVolumeTransmissionRay( const in vec3 n, const in vec3 v, const in float thickness, const in float ior, const in mat4 modelMatrix ) {
		vec3 refractionVector = refract( - v, normalize( n ), 1.0 / ior );
		vec3 modelScale;
		modelScale.x = length( vec3( modelMatrix[ 0 ].xyz ) );
		modelScale.y = length( vec3( modelMatrix[ 1 ].xyz ) );
		modelScale.z = length( vec3( modelMatrix[ 2 ].xyz ) );
		return normalize( refractionVector ) * thickness * modelScale;
	}
	float applyIorToRoughness( const in float roughness, const in float ior ) {
		return roughness * clamp( ior * 2.0 - 2.0, 0.0, 1.0 );
	}
	vec4 getTransmissionSample( const in vec2 fragCoord, const in float roughness, const in float ior ) {
		float lod = log2( transmissionSamplerSize.x ) * applyIorToRoughness( roughness, ior );
		return textureBicubic( transmissionSamplerMap, fragCoord.xy, lod );
	}
	vec3 volumeAttenuation( const in float transmissionDistance, const in vec3 attenuationColor, const in float attenuationDistance ) {
		if ( isinf( attenuationDistance ) ) {
			return vec3( 1.0 );
		} else {
			vec3 attenuationCoefficient = -log( attenuationColor ) / attenuationDistance;
			vec3 transmittance = exp( - attenuationCoefficient * transmissionDistance );			return transmittance;
		}
	}
	vec4 getIBLVolumeRefraction( const in vec3 n, const in vec3 v, const in float roughness, const in vec3 diffuseColor,
		const in vec3 specularColor, const in float specularF90, const in vec3 position, const in mat4 modelMatrix,
		const in mat4 viewMatrix, const in mat4 projMatrix, const in float dispersion, const in float ior, const in float thickness,
		const in vec3 attenuationColor, const in float attenuationDistance ) {
		vec4 transmittedLight;
		vec3 transmittance;
		#ifdef USE_DISPERSION
			float halfSpread = ( ior - 1.0 ) * 0.025 * dispersion;
			vec3 iors = vec3( ior - halfSpread, ior, ior + halfSpread );
			for ( int i = 0; i < 3; i ++ ) {
				vec3 transmissionRay = getVolumeTransmissionRay( n, v, thickness, iors[ i ], modelMatrix );
				vec3 refractedRayExit = position + transmissionRay;
				vec4 ndcPos = projMatrix * viewMatrix * vec4( refractedRayExit, 1.0 );
				vec2 refractionCoords = ndcPos.xy / ndcPos.w;
				refractionCoords += 1.0;
				refractionCoords /= 2.0;
				vec4 transmissionSample = getTransmissionSample( refractionCoords, roughness, iors[ i ] );
				transmittedLight[ i ] = transmissionSample[ i ];
				transmittedLight.a += transmissionSample.a;
				transmittance[ i ] = diffuseColor[ i ] * volumeAttenuation( length( transmissionRay ), attenuationColor, attenuationDistance )[ i ];
			}
			transmittedLight.a /= 3.0;
		#else
			vec3 transmissionRay = getVolumeTransmissionRay( n, v, thickness, ior, modelMatrix );
			vec3 refractedRayExit = position + transmissionRay;
			vec4 ndcPos = projMatrix * viewMatrix * vec4( refractedRayExit, 1.0 );
			vec2 refractionCoords = ndcPos.xy / ndcPos.w;
			refractionCoords += 1.0;
			refractionCoords /= 2.0;
			transmittedLight = getTransmissionSample( refractionCoords, roughness, ior );
			transmittance = diffuseColor * volumeAttenuation( length( transmissionRay ), attenuationColor, attenuationDistance );
		#endif
		vec3 attenuatedColor = transmittance * transmittedLight.rgb;
		vec3 F = EnvironmentBRDF( n, v, specularColor, specularF90, roughness );
		float transmittanceFactor = ( transmittance.r + transmittance.g + transmittance.b ) / 3.0;
		return vec4( ( 1.0 - F ) * attenuatedColor, 1.0 - ( 1.0 - transmittedLight.a ) * transmittanceFactor );
	}
#endif`;
  var h0 = `#if defined( USE_UV ) || defined( USE_ANISOTROPY )
	varying vec2 vUv;
#endif
#ifdef USE_MAP
	varying vec2 vMapUv;
#endif
#ifdef USE_ALPHAMAP
	varying vec2 vAlphaMapUv;
#endif
#ifdef USE_LIGHTMAP
	varying vec2 vLightMapUv;
#endif
#ifdef USE_AOMAP
	varying vec2 vAoMapUv;
#endif
#ifdef USE_BUMPMAP
	varying vec2 vBumpMapUv;
#endif
#ifdef USE_NORMALMAP
	varying vec2 vNormalMapUv;
#endif
#ifdef USE_EMISSIVEMAP
	varying vec2 vEmissiveMapUv;
#endif
#ifdef USE_METALNESSMAP
	varying vec2 vMetalnessMapUv;
#endif
#ifdef USE_ROUGHNESSMAP
	varying vec2 vRoughnessMapUv;
#endif
#ifdef USE_ANISOTROPYMAP
	varying vec2 vAnisotropyMapUv;
#endif
#ifdef USE_CLEARCOATMAP
	varying vec2 vClearcoatMapUv;
#endif
#ifdef USE_CLEARCOAT_NORMALMAP
	varying vec2 vClearcoatNormalMapUv;
#endif
#ifdef USE_CLEARCOAT_ROUGHNESSMAP
	varying vec2 vClearcoatRoughnessMapUv;
#endif
#ifdef USE_IRIDESCENCEMAP
	varying vec2 vIridescenceMapUv;
#endif
#ifdef USE_IRIDESCENCE_THICKNESSMAP
	varying vec2 vIridescenceThicknessMapUv;
#endif
#ifdef USE_SHEEN_COLORMAP
	varying vec2 vSheenColorMapUv;
#endif
#ifdef USE_SHEEN_ROUGHNESSMAP
	varying vec2 vSheenRoughnessMapUv;
#endif
#ifdef USE_SPECULARMAP
	varying vec2 vSpecularMapUv;
#endif
#ifdef USE_SPECULAR_COLORMAP
	varying vec2 vSpecularColorMapUv;
#endif
#ifdef USE_SPECULAR_INTENSITYMAP
	varying vec2 vSpecularIntensityMapUv;
#endif
#ifdef USE_TRANSMISSIONMAP
	uniform mat3 transmissionMapTransform;
	varying vec2 vTransmissionMapUv;
#endif
#ifdef USE_THICKNESSMAP
	uniform mat3 thicknessMapTransform;
	varying vec2 vThicknessMapUv;
#endif`;
  var u0 = `#if defined( USE_UV ) || defined( USE_ANISOTROPY )
	varying vec2 vUv;
#endif
#ifdef USE_MAP
	uniform mat3 mapTransform;
	varying vec2 vMapUv;
#endif
#ifdef USE_ALPHAMAP
	uniform mat3 alphaMapTransform;
	varying vec2 vAlphaMapUv;
#endif
#ifdef USE_LIGHTMAP
	uniform mat3 lightMapTransform;
	varying vec2 vLightMapUv;
#endif
#ifdef USE_AOMAP
	uniform mat3 aoMapTransform;
	varying vec2 vAoMapUv;
#endif
#ifdef USE_BUMPMAP
	uniform mat3 bumpMapTransform;
	varying vec2 vBumpMapUv;
#endif
#ifdef USE_NORMALMAP
	uniform mat3 normalMapTransform;
	varying vec2 vNormalMapUv;
#endif
#ifdef USE_DISPLACEMENTMAP
	uniform mat3 displacementMapTransform;
	varying vec2 vDisplacementMapUv;
#endif
#ifdef USE_EMISSIVEMAP
	uniform mat3 emissiveMapTransform;
	varying vec2 vEmissiveMapUv;
#endif
#ifdef USE_METALNESSMAP
	uniform mat3 metalnessMapTransform;
	varying vec2 vMetalnessMapUv;
#endif
#ifdef USE_ROUGHNESSMAP
	uniform mat3 roughnessMapTransform;
	varying vec2 vRoughnessMapUv;
#endif
#ifdef USE_ANISOTROPYMAP
	uniform mat3 anisotropyMapTransform;
	varying vec2 vAnisotropyMapUv;
#endif
#ifdef USE_CLEARCOATMAP
	uniform mat3 clearcoatMapTransform;
	varying vec2 vClearcoatMapUv;
#endif
#ifdef USE_CLEARCOAT_NORMALMAP
	uniform mat3 clearcoatNormalMapTransform;
	varying vec2 vClearcoatNormalMapUv;
#endif
#ifdef USE_CLEARCOAT_ROUGHNESSMAP
	uniform mat3 clearcoatRoughnessMapTransform;
	varying vec2 vClearcoatRoughnessMapUv;
#endif
#ifdef USE_SHEEN_COLORMAP
	uniform mat3 sheenColorMapTransform;
	varying vec2 vSheenColorMapUv;
#endif
#ifdef USE_SHEEN_ROUGHNESSMAP
	uniform mat3 sheenRoughnessMapTransform;
	varying vec2 vSheenRoughnessMapUv;
#endif
#ifdef USE_IRIDESCENCEMAP
	uniform mat3 iridescenceMapTransform;
	varying vec2 vIridescenceMapUv;
#endif
#ifdef USE_IRIDESCENCE_THICKNESSMAP
	uniform mat3 iridescenceThicknessMapTransform;
	varying vec2 vIridescenceThicknessMapUv;
#endif
#ifdef USE_SPECULARMAP
	uniform mat3 specularMapTransform;
	varying vec2 vSpecularMapUv;
#endif
#ifdef USE_SPECULAR_COLORMAP
	uniform mat3 specularColorMapTransform;
	varying vec2 vSpecularColorMapUv;
#endif
#ifdef USE_SPECULAR_INTENSITYMAP
	uniform mat3 specularIntensityMapTransform;
	varying vec2 vSpecularIntensityMapUv;
#endif
#ifdef USE_TRANSMISSIONMAP
	uniform mat3 transmissionMapTransform;
	varying vec2 vTransmissionMapUv;
#endif
#ifdef USE_THICKNESSMAP
	uniform mat3 thicknessMapTransform;
	varying vec2 vThicknessMapUv;
#endif`;
  var d0 = `#if defined( USE_UV ) || defined( USE_ANISOTROPY )
	vUv = vec3( uv, 1 ).xy;
#endif
#ifdef USE_MAP
	vMapUv = ( mapTransform * vec3( MAP_UV, 1 ) ).xy;
#endif
#ifdef USE_ALPHAMAP
	vAlphaMapUv = ( alphaMapTransform * vec3( ALPHAMAP_UV, 1 ) ).xy;
#endif
#ifdef USE_LIGHTMAP
	vLightMapUv = ( lightMapTransform * vec3( LIGHTMAP_UV, 1 ) ).xy;
#endif
#ifdef USE_AOMAP
	vAoMapUv = ( aoMapTransform * vec3( AOMAP_UV, 1 ) ).xy;
#endif
#ifdef USE_BUMPMAP
	vBumpMapUv = ( bumpMapTransform * vec3( BUMPMAP_UV, 1 ) ).xy;
#endif
#ifdef USE_NORMALMAP
	vNormalMapUv = ( normalMapTransform * vec3( NORMALMAP_UV, 1 ) ).xy;
#endif
#ifdef USE_DISPLACEMENTMAP
	vDisplacementMapUv = ( displacementMapTransform * vec3( DISPLACEMENTMAP_UV, 1 ) ).xy;
#endif
#ifdef USE_EMISSIVEMAP
	vEmissiveMapUv = ( emissiveMapTransform * vec3( EMISSIVEMAP_UV, 1 ) ).xy;
#endif
#ifdef USE_METALNESSMAP
	vMetalnessMapUv = ( metalnessMapTransform * vec3( METALNESSMAP_UV, 1 ) ).xy;
#endif
#ifdef USE_ROUGHNESSMAP
	vRoughnessMapUv = ( roughnessMapTransform * vec3( ROUGHNESSMAP_UV, 1 ) ).xy;
#endif
#ifdef USE_ANISOTROPYMAP
	vAnisotropyMapUv = ( anisotropyMapTransform * vec3( ANISOTROPYMAP_UV, 1 ) ).xy;
#endif
#ifdef USE_CLEARCOATMAP
	vClearcoatMapUv = ( clearcoatMapTransform * vec3( CLEARCOATMAP_UV, 1 ) ).xy;
#endif
#ifdef USE_CLEARCOAT_NORMALMAP
	vClearcoatNormalMapUv = ( clearcoatNormalMapTransform * vec3( CLEARCOAT_NORMALMAP_UV, 1 ) ).xy;
#endif
#ifdef USE_CLEARCOAT_ROUGHNESSMAP
	vClearcoatRoughnessMapUv = ( clearcoatRoughnessMapTransform * vec3( CLEARCOAT_ROUGHNESSMAP_UV, 1 ) ).xy;
#endif
#ifdef USE_IRIDESCENCEMAP
	vIridescenceMapUv = ( iridescenceMapTransform * vec3( IRIDESCENCEMAP_UV, 1 ) ).xy;
#endif
#ifdef USE_IRIDESCENCE_THICKNESSMAP
	vIridescenceThicknessMapUv = ( iridescenceThicknessMapTransform * vec3( IRIDESCENCE_THICKNESSMAP_UV, 1 ) ).xy;
#endif
#ifdef USE_SHEEN_COLORMAP
	vSheenColorMapUv = ( sheenColorMapTransform * vec3( SHEEN_COLORMAP_UV, 1 ) ).xy;
#endif
#ifdef USE_SHEEN_ROUGHNESSMAP
	vSheenRoughnessMapUv = ( sheenRoughnessMapTransform * vec3( SHEEN_ROUGHNESSMAP_UV, 1 ) ).xy;
#endif
#ifdef USE_SPECULARMAP
	vSpecularMapUv = ( specularMapTransform * vec3( SPECULARMAP_UV, 1 ) ).xy;
#endif
#ifdef USE_SPECULAR_COLORMAP
	vSpecularColorMapUv = ( specularColorMapTransform * vec3( SPECULAR_COLORMAP_UV, 1 ) ).xy;
#endif
#ifdef USE_SPECULAR_INTENSITYMAP
	vSpecularIntensityMapUv = ( specularIntensityMapTransform * vec3( SPECULAR_INTENSITYMAP_UV, 1 ) ).xy;
#endif
#ifdef USE_TRANSMISSIONMAP
	vTransmissionMapUv = ( transmissionMapTransform * vec3( TRANSMISSIONMAP_UV, 1 ) ).xy;
#endif
#ifdef USE_THICKNESSMAP
	vThicknessMapUv = ( thicknessMapTransform * vec3( THICKNESSMAP_UV, 1 ) ).xy;
#endif`;
  var f0 = `#if defined( USE_ENVMAP ) || defined( DISTANCE ) || defined ( USE_SHADOWMAP ) || defined ( USE_TRANSMISSION ) || NUM_SPOT_LIGHT_COORDS > 0
	vec4 worldPosition = vec4( transformed, 1.0 );
	#ifdef USE_BATCHING
		worldPosition = batchingMatrix * worldPosition;
	#endif
	#ifdef USE_INSTANCING
		worldPosition = instanceMatrix * worldPosition;
	#endif
	worldPosition = modelMatrix * worldPosition;
#endif`;
  var p0 = `varying vec2 vUv;
uniform mat3 uvTransform;
void main() {
	vUv = ( uvTransform * vec3( uv, 1 ) ).xy;
	gl_Position = vec4( position.xy, 1.0, 1.0 );
}`;
  var m0 = `uniform sampler2D t2D;
uniform float backgroundIntensity;
varying vec2 vUv;
void main() {
	vec4 texColor = texture2D( t2D, vUv );
	#ifdef DECODE_VIDEO_TEXTURE
		texColor = vec4( mix( pow( texColor.rgb * 0.9478672986 + vec3( 0.0521327014 ), vec3( 2.4 ) ), texColor.rgb * 0.0773993808, vec3( lessThanEqual( texColor.rgb, vec3( 0.04045 ) ) ) ), texColor.w );
	#endif
	texColor.rgb *= backgroundIntensity;
	gl_FragColor = texColor;
	#include <tonemapping_fragment>
	#include <colorspace_fragment>
}`;
  var g0 = `varying vec3 vWorldDirection;
#include <common>
void main() {
	vWorldDirection = transformDirection( position, modelMatrix );
	#include <begin_vertex>
	#include <project_vertex>
	gl_Position.z = gl_Position.w;
}`;
  var _0 = `#ifdef ENVMAP_TYPE_CUBE
	uniform samplerCube envMap;
#elif defined( ENVMAP_TYPE_CUBE_UV )
	uniform sampler2D envMap;
#endif
uniform float flipEnvMap;
uniform float backgroundBlurriness;
uniform float backgroundIntensity;
uniform mat3 backgroundRotation;
varying vec3 vWorldDirection;
#include <cube_uv_reflection_fragment>
void main() {
	#ifdef ENVMAP_TYPE_CUBE
		vec4 texColor = textureCube( envMap, backgroundRotation * vec3( flipEnvMap * vWorldDirection.x, vWorldDirection.yz ) );
	#elif defined( ENVMAP_TYPE_CUBE_UV )
		vec4 texColor = textureCubeUV( envMap, backgroundRotation * vWorldDirection, backgroundBlurriness );
	#else
		vec4 texColor = vec4( 0.0, 0.0, 0.0, 1.0 );
	#endif
	texColor.rgb *= backgroundIntensity;
	gl_FragColor = texColor;
	#include <tonemapping_fragment>
	#include <colorspace_fragment>
}`;
  var x0 = `varying vec3 vWorldDirection;
#include <common>
void main() {
	vWorldDirection = transformDirection( position, modelMatrix );
	#include <begin_vertex>
	#include <project_vertex>
	gl_Position.z = gl_Position.w;
}`;
  var v0 = `uniform samplerCube tCube;
uniform float tFlip;
uniform float opacity;
varying vec3 vWorldDirection;
void main() {
	vec4 texColor = textureCube( tCube, vec3( tFlip * vWorldDirection.x, vWorldDirection.yz ) );
	gl_FragColor = texColor;
	gl_FragColor.a *= opacity;
	#include <tonemapping_fragment>
	#include <colorspace_fragment>
}`;
  var y0 = `#include <common>
#include <batching_pars_vertex>
#include <uv_pars_vertex>
#include <displacementmap_pars_vertex>
#include <morphtarget_pars_vertex>
#include <skinning_pars_vertex>
#include <logdepthbuf_pars_vertex>
#include <clipping_planes_pars_vertex>
varying vec2 vHighPrecisionZW;
void main() {
	#include <uv_vertex>
	#include <batching_vertex>
	#include <skinbase_vertex>
	#include <morphinstance_vertex>
	#ifdef USE_DISPLACEMENTMAP
		#include <beginnormal_vertex>
		#include <morphnormal_vertex>
		#include <skinnormal_vertex>
	#endif
	#include <begin_vertex>
	#include <morphtarget_vertex>
	#include <skinning_vertex>
	#include <displacementmap_vertex>
	#include <project_vertex>
	#include <logdepthbuf_vertex>
	#include <clipping_planes_vertex>
	vHighPrecisionZW = gl_Position.zw;
}`;
  var M0 = `#if DEPTH_PACKING == 3200
	uniform float opacity;
#endif
#include <common>
#include <packing>
#include <uv_pars_fragment>
#include <map_pars_fragment>
#include <alphamap_pars_fragment>
#include <alphatest_pars_fragment>
#include <alphahash_pars_fragment>
#include <logdepthbuf_pars_fragment>
#include <clipping_planes_pars_fragment>
varying vec2 vHighPrecisionZW;
void main() {
	vec4 diffuseColor = vec4( 1.0 );
	#include <clipping_planes_fragment>
	#if DEPTH_PACKING == 3200
		diffuseColor.a = opacity;
	#endif
	#include <map_fragment>
	#include <alphamap_fragment>
	#include <alphatest_fragment>
	#include <alphahash_fragment>
	#include <logdepthbuf_fragment>
	float fragCoordZ = 0.5 * vHighPrecisionZW[0] / vHighPrecisionZW[1] + 0.5;
	#if DEPTH_PACKING == 3200
		gl_FragColor = vec4( vec3( 1.0 - fragCoordZ ), opacity );
	#elif DEPTH_PACKING == 3201
		gl_FragColor = packDepthToRGBA( fragCoordZ );
	#elif DEPTH_PACKING == 3202
		gl_FragColor = vec4( packDepthToRGB( fragCoordZ ), 1.0 );
	#elif DEPTH_PACKING == 3203
		gl_FragColor = vec4( packDepthToRG( fragCoordZ ), 0.0, 1.0 );
	#endif
}`;
  var S0 = `#define DISTANCE
varying vec3 vWorldPosition;
#include <common>
#include <batching_pars_vertex>
#include <uv_pars_vertex>
#include <displacementmap_pars_vertex>
#include <morphtarget_pars_vertex>
#include <skinning_pars_vertex>
#include <clipping_planes_pars_vertex>
void main() {
	#include <uv_vertex>
	#include <batching_vertex>
	#include <skinbase_vertex>
	#include <morphinstance_vertex>
	#ifdef USE_DISPLACEMENTMAP
		#include <beginnormal_vertex>
		#include <morphnormal_vertex>
		#include <skinnormal_vertex>
	#endif
	#include <begin_vertex>
	#include <morphtarget_vertex>
	#include <skinning_vertex>
	#include <displacementmap_vertex>
	#include <project_vertex>
	#include <worldpos_vertex>
	#include <clipping_planes_vertex>
	vWorldPosition = worldPosition.xyz;
}`;
  var b0 = `#define DISTANCE
uniform vec3 referencePosition;
uniform float nearDistance;
uniform float farDistance;
varying vec3 vWorldPosition;
#include <common>
#include <packing>
#include <uv_pars_fragment>
#include <map_pars_fragment>
#include <alphamap_pars_fragment>
#include <alphatest_pars_fragment>
#include <alphahash_pars_fragment>
#include <clipping_planes_pars_fragment>
void main () {
	vec4 diffuseColor = vec4( 1.0 );
	#include <clipping_planes_fragment>
	#include <map_fragment>
	#include <alphamap_fragment>
	#include <alphatest_fragment>
	#include <alphahash_fragment>
	float dist = length( vWorldPosition - referencePosition );
	dist = ( dist - nearDistance ) / ( farDistance - nearDistance );
	dist = saturate( dist );
	gl_FragColor = packDepthToRGBA( dist );
}`;
  var E0 = `varying vec3 vWorldDirection;
#include <common>
void main() {
	vWorldDirection = transformDirection( position, modelMatrix );
	#include <begin_vertex>
	#include <project_vertex>
}`;
  var T0 = `uniform sampler2D tEquirect;
varying vec3 vWorldDirection;
#include <common>
void main() {
	vec3 direction = normalize( vWorldDirection );
	vec2 sampleUV = equirectUv( direction );
	gl_FragColor = texture2D( tEquirect, sampleUV );
	#include <tonemapping_fragment>
	#include <colorspace_fragment>
}`;
  var A0 = `uniform float scale;
attribute float lineDistance;
varying float vLineDistance;
#include <common>
#include <uv_pars_vertex>
#include <color_pars_vertex>
#include <fog_pars_vertex>
#include <morphtarget_pars_vertex>
#include <logdepthbuf_pars_vertex>
#include <clipping_planes_pars_vertex>
void main() {
	vLineDistance = scale * lineDistance;
	#include <uv_vertex>
	#include <color_vertex>
	#include <morphinstance_vertex>
	#include <morphcolor_vertex>
	#include <begin_vertex>
	#include <morphtarget_vertex>
	#include <project_vertex>
	#include <logdepthbuf_vertex>
	#include <clipping_planes_vertex>
	#include <fog_vertex>
}`;
  var w0 = `uniform vec3 diffuse;
uniform float opacity;
uniform float dashSize;
uniform float totalSize;
varying float vLineDistance;
#include <common>
#include <color_pars_fragment>
#include <uv_pars_fragment>
#include <map_pars_fragment>
#include <fog_pars_fragment>
#include <logdepthbuf_pars_fragment>
#include <clipping_planes_pars_fragment>
void main() {
	vec4 diffuseColor = vec4( diffuse, opacity );
	#include <clipping_planes_fragment>
	if ( mod( vLineDistance, totalSize ) > dashSize ) {
		discard;
	}
	vec3 outgoingLight = vec3( 0.0 );
	#include <logdepthbuf_fragment>
	#include <map_fragment>
	#include <color_fragment>
	outgoingLight = diffuseColor.rgb;
	#include <opaque_fragment>
	#include <tonemapping_fragment>
	#include <colorspace_fragment>
	#include <fog_fragment>
	#include <premultiplied_alpha_fragment>
}`;
  var C0 = `#include <common>
#include <batching_pars_vertex>
#include <uv_pars_vertex>
#include <envmap_pars_vertex>
#include <color_pars_vertex>
#include <fog_pars_vertex>
#include <morphtarget_pars_vertex>
#include <skinning_pars_vertex>
#include <logdepthbuf_pars_vertex>
#include <clipping_planes_pars_vertex>
void main() {
	#include <uv_vertex>
	#include <color_vertex>
	#include <morphinstance_vertex>
	#include <morphcolor_vertex>
	#include <batching_vertex>
	#if defined ( USE_ENVMAP ) || defined ( USE_SKINNING )
		#include <beginnormal_vertex>
		#include <morphnormal_vertex>
		#include <skinbase_vertex>
		#include <skinnormal_vertex>
		#include <defaultnormal_vertex>
	#endif
	#include <begin_vertex>
	#include <morphtarget_vertex>
	#include <skinning_vertex>
	#include <project_vertex>
	#include <logdepthbuf_vertex>
	#include <clipping_planes_vertex>
	#include <worldpos_vertex>
	#include <envmap_vertex>
	#include <fog_vertex>
}`;
  var R0 = `uniform vec3 diffuse;
uniform float opacity;
#ifndef FLAT_SHADED
	varying vec3 vNormal;
#endif
#include <common>
#include <dithering_pars_fragment>
#include <color_pars_fragment>
#include <uv_pars_fragment>
#include <map_pars_fragment>
#include <alphamap_pars_fragment>
#include <alphatest_pars_fragment>
#include <alphahash_pars_fragment>
#include <aomap_pars_fragment>
#include <lightmap_pars_fragment>
#include <envmap_common_pars_fragment>
#include <envmap_pars_fragment>
#include <fog_pars_fragment>
#include <specularmap_pars_fragment>
#include <logdepthbuf_pars_fragment>
#include <clipping_planes_pars_fragment>
void main() {
	vec4 diffuseColor = vec4( diffuse, opacity );
	#include <clipping_planes_fragment>
	#include <logdepthbuf_fragment>
	#include <map_fragment>
	#include <color_fragment>
	#include <alphamap_fragment>
	#include <alphatest_fragment>
	#include <alphahash_fragment>
	#include <specularmap_fragment>
	ReflectedLight reflectedLight = ReflectedLight( vec3( 0.0 ), vec3( 0.0 ), vec3( 0.0 ), vec3( 0.0 ) );
	#ifdef USE_LIGHTMAP
		vec4 lightMapTexel = texture2D( lightMap, vLightMapUv );
		reflectedLight.indirectDiffuse += lightMapTexel.rgb * lightMapIntensity * RECIPROCAL_PI;
	#else
		reflectedLight.indirectDiffuse += vec3( 1.0 );
	#endif
	#include <aomap_fragment>
	reflectedLight.indirectDiffuse *= diffuseColor.rgb;
	vec3 outgoingLight = reflectedLight.indirectDiffuse;
	#include <envmap_fragment>
	#include <opaque_fragment>
	#include <tonemapping_fragment>
	#include <colorspace_fragment>
	#include <fog_fragment>
	#include <premultiplied_alpha_fragment>
	#include <dithering_fragment>
}`;
  var I0 = `#define LAMBERT
varying vec3 vViewPosition;
#include <common>
#include <batching_pars_vertex>
#include <uv_pars_vertex>
#include <displacementmap_pars_vertex>
#include <envmap_pars_vertex>
#include <color_pars_vertex>
#include <fog_pars_vertex>
#include <normal_pars_vertex>
#include <morphtarget_pars_vertex>
#include <skinning_pars_vertex>
#include <shadowmap_pars_vertex>
#include <logdepthbuf_pars_vertex>
#include <clipping_planes_pars_vertex>
void main() {
	#include <uv_vertex>
	#include <color_vertex>
	#include <morphinstance_vertex>
	#include <morphcolor_vertex>
	#include <batching_vertex>
	#include <beginnormal_vertex>
	#include <morphnormal_vertex>
	#include <skinbase_vertex>
	#include <skinnormal_vertex>
	#include <defaultnormal_vertex>
	#include <normal_vertex>
	#include <begin_vertex>
	#include <morphtarget_vertex>
	#include <skinning_vertex>
	#include <displacementmap_vertex>
	#include <project_vertex>
	#include <logdepthbuf_vertex>
	#include <clipping_planes_vertex>
	vViewPosition = - mvPosition.xyz;
	#include <worldpos_vertex>
	#include <envmap_vertex>
	#include <shadowmap_vertex>
	#include <fog_vertex>
}`;
  var P0 = `#define LAMBERT
uniform vec3 diffuse;
uniform vec3 emissive;
uniform float opacity;
#include <common>
#include <packing>
#include <dithering_pars_fragment>
#include <color_pars_fragment>
#include <uv_pars_fragment>
#include <map_pars_fragment>
#include <alphamap_pars_fragment>
#include <alphatest_pars_fragment>
#include <alphahash_pars_fragment>
#include <aomap_pars_fragment>
#include <lightmap_pars_fragment>
#include <emissivemap_pars_fragment>
#include <envmap_common_pars_fragment>
#include <envmap_pars_fragment>
#include <fog_pars_fragment>
#include <bsdfs>
#include <lights_pars_begin>
#include <normal_pars_fragment>
#include <lights_lambert_pars_fragment>
#include <shadowmap_pars_fragment>
#include <bumpmap_pars_fragment>
#include <normalmap_pars_fragment>
#include <specularmap_pars_fragment>
#include <logdepthbuf_pars_fragment>
#include <clipping_planes_pars_fragment>
void main() {
	vec4 diffuseColor = vec4( diffuse, opacity );
	#include <clipping_planes_fragment>
	ReflectedLight reflectedLight = ReflectedLight( vec3( 0.0 ), vec3( 0.0 ), vec3( 0.0 ), vec3( 0.0 ) );
	vec3 totalEmissiveRadiance = emissive;
	#include <logdepthbuf_fragment>
	#include <map_fragment>
	#include <color_fragment>
	#include <alphamap_fragment>
	#include <alphatest_fragment>
	#include <alphahash_fragment>
	#include <specularmap_fragment>
	#include <normal_fragment_begin>
	#include <normal_fragment_maps>
	#include <emissivemap_fragment>
	#include <lights_lambert_fragment>
	#include <lights_fragment_begin>
	#include <lights_fragment_maps>
	#include <lights_fragment_end>
	#include <aomap_fragment>
	vec3 outgoingLight = reflectedLight.directDiffuse + reflectedLight.indirectDiffuse + totalEmissiveRadiance;
	#include <envmap_fragment>
	#include <opaque_fragment>
	#include <tonemapping_fragment>
	#include <colorspace_fragment>
	#include <fog_fragment>
	#include <premultiplied_alpha_fragment>
	#include <dithering_fragment>
}`;
  var L0 = `#define MATCAP
varying vec3 vViewPosition;
#include <common>
#include <batching_pars_vertex>
#include <uv_pars_vertex>
#include <color_pars_vertex>
#include <displacementmap_pars_vertex>
#include <fog_pars_vertex>
#include <normal_pars_vertex>
#include <morphtarget_pars_vertex>
#include <skinning_pars_vertex>
#include <logdepthbuf_pars_vertex>
#include <clipping_planes_pars_vertex>
void main() {
	#include <uv_vertex>
	#include <color_vertex>
	#include <morphinstance_vertex>
	#include <morphcolor_vertex>
	#include <batching_vertex>
	#include <beginnormal_vertex>
	#include <morphnormal_vertex>
	#include <skinbase_vertex>
	#include <skinnormal_vertex>
	#include <defaultnormal_vertex>
	#include <normal_vertex>
	#include <begin_vertex>
	#include <morphtarget_vertex>
	#include <skinning_vertex>
	#include <displacementmap_vertex>
	#include <project_vertex>
	#include <logdepthbuf_vertex>
	#include <clipping_planes_vertex>
	#include <fog_vertex>
	vViewPosition = - mvPosition.xyz;
}`;
  var D0 = `#define MATCAP
uniform vec3 diffuse;
uniform float opacity;
uniform sampler2D matcap;
varying vec3 vViewPosition;
#include <common>
#include <dithering_pars_fragment>
#include <color_pars_fragment>
#include <uv_pars_fragment>
#include <map_pars_fragment>
#include <alphamap_pars_fragment>
#include <alphatest_pars_fragment>
#include <alphahash_pars_fragment>
#include <fog_pars_fragment>
#include <normal_pars_fragment>
#include <bumpmap_pars_fragment>
#include <normalmap_pars_fragment>
#include <logdepthbuf_pars_fragment>
#include <clipping_planes_pars_fragment>
void main() {
	vec4 diffuseColor = vec4( diffuse, opacity );
	#include <clipping_planes_fragment>
	#include <logdepthbuf_fragment>
	#include <map_fragment>
	#include <color_fragment>
	#include <alphamap_fragment>
	#include <alphatest_fragment>
	#include <alphahash_fragment>
	#include <normal_fragment_begin>
	#include <normal_fragment_maps>
	vec3 viewDir = normalize( vViewPosition );
	vec3 x = normalize( vec3( viewDir.z, 0.0, - viewDir.x ) );
	vec3 y = cross( viewDir, x );
	vec2 uv = vec2( dot( x, normal ), dot( y, normal ) ) * 0.495 + 0.5;
	#ifdef USE_MATCAP
		vec4 matcapColor = texture2D( matcap, uv );
	#else
		vec4 matcapColor = vec4( vec3( mix( 0.2, 0.8, uv.y ) ), 1.0 );
	#endif
	vec3 outgoingLight = diffuseColor.rgb * matcapColor.rgb;
	#include <opaque_fragment>
	#include <tonemapping_fragment>
	#include <colorspace_fragment>
	#include <fog_fragment>
	#include <premultiplied_alpha_fragment>
	#include <dithering_fragment>
}`;
  var U0 = `#define NORMAL
#if defined( FLAT_SHADED ) || defined( USE_BUMPMAP ) || defined( USE_NORMALMAP_TANGENTSPACE )
	varying vec3 vViewPosition;
#endif
#include <common>
#include <batching_pars_vertex>
#include <uv_pars_vertex>
#include <displacementmap_pars_vertex>
#include <normal_pars_vertex>
#include <morphtarget_pars_vertex>
#include <skinning_pars_vertex>
#include <logdepthbuf_pars_vertex>
#include <clipping_planes_pars_vertex>
void main() {
	#include <uv_vertex>
	#include <batching_vertex>
	#include <beginnormal_vertex>
	#include <morphinstance_vertex>
	#include <morphnormal_vertex>
	#include <skinbase_vertex>
	#include <skinnormal_vertex>
	#include <defaultnormal_vertex>
	#include <normal_vertex>
	#include <begin_vertex>
	#include <morphtarget_vertex>
	#include <skinning_vertex>
	#include <displacementmap_vertex>
	#include <project_vertex>
	#include <logdepthbuf_vertex>
	#include <clipping_planes_vertex>
#if defined( FLAT_SHADED ) || defined( USE_BUMPMAP ) || defined( USE_NORMALMAP_TANGENTSPACE )
	vViewPosition = - mvPosition.xyz;
#endif
}`;
  var N0 = `#define NORMAL
uniform float opacity;
#if defined( FLAT_SHADED ) || defined( USE_BUMPMAP ) || defined( USE_NORMALMAP_TANGENTSPACE )
	varying vec3 vViewPosition;
#endif
#include <packing>
#include <uv_pars_fragment>
#include <normal_pars_fragment>
#include <bumpmap_pars_fragment>
#include <normalmap_pars_fragment>
#include <logdepthbuf_pars_fragment>
#include <clipping_planes_pars_fragment>
void main() {
	vec4 diffuseColor = vec4( 0.0, 0.0, 0.0, opacity );
	#include <clipping_planes_fragment>
	#include <logdepthbuf_fragment>
	#include <normal_fragment_begin>
	#include <normal_fragment_maps>
	gl_FragColor = vec4( packNormalToRGB( normal ), diffuseColor.a );
	#ifdef OPAQUE
		gl_FragColor.a = 1.0;
	#endif
}`;
  var F0 = `#define PHONG
varying vec3 vViewPosition;
#include <common>
#include <batching_pars_vertex>
#include <uv_pars_vertex>
#include <displacementmap_pars_vertex>
#include <envmap_pars_vertex>
#include <color_pars_vertex>
#include <fog_pars_vertex>
#include <normal_pars_vertex>
#include <morphtarget_pars_vertex>
#include <skinning_pars_vertex>
#include <shadowmap_pars_vertex>
#include <logdepthbuf_pars_vertex>
#include <clipping_planes_pars_vertex>
void main() {
	#include <uv_vertex>
	#include <color_vertex>
	#include <morphcolor_vertex>
	#include <batching_vertex>
	#include <beginnormal_vertex>
	#include <morphinstance_vertex>
	#include <morphnormal_vertex>
	#include <skinbase_vertex>
	#include <skinnormal_vertex>
	#include <defaultnormal_vertex>
	#include <normal_vertex>
	#include <begin_vertex>
	#include <morphtarget_vertex>
	#include <skinning_vertex>
	#include <displacementmap_vertex>
	#include <project_vertex>
	#include <logdepthbuf_vertex>
	#include <clipping_planes_vertex>
	vViewPosition = - mvPosition.xyz;
	#include <worldpos_vertex>
	#include <envmap_vertex>
	#include <shadowmap_vertex>
	#include <fog_vertex>
}`;
  var O0 = `#define PHONG
uniform vec3 diffuse;
uniform vec3 emissive;
uniform vec3 specular;
uniform float shininess;
uniform float opacity;
#include <common>
#include <packing>
#include <dithering_pars_fragment>
#include <color_pars_fragment>
#include <uv_pars_fragment>
#include <map_pars_fragment>
#include <alphamap_pars_fragment>
#include <alphatest_pars_fragment>
#include <alphahash_pars_fragment>
#include <aomap_pars_fragment>
#include <lightmap_pars_fragment>
#include <emissivemap_pars_fragment>
#include <envmap_common_pars_fragment>
#include <envmap_pars_fragment>
#include <fog_pars_fragment>
#include <bsdfs>
#include <lights_pars_begin>
#include <normal_pars_fragment>
#include <lights_phong_pars_fragment>
#include <shadowmap_pars_fragment>
#include <bumpmap_pars_fragment>
#include <normalmap_pars_fragment>
#include <specularmap_pars_fragment>
#include <logdepthbuf_pars_fragment>
#include <clipping_planes_pars_fragment>
void main() {
	vec4 diffuseColor = vec4( diffuse, opacity );
	#include <clipping_planes_fragment>
	ReflectedLight reflectedLight = ReflectedLight( vec3( 0.0 ), vec3( 0.0 ), vec3( 0.0 ), vec3( 0.0 ) );
	vec3 totalEmissiveRadiance = emissive;
	#include <logdepthbuf_fragment>
	#include <map_fragment>
	#include <color_fragment>
	#include <alphamap_fragment>
	#include <alphatest_fragment>
	#include <alphahash_fragment>
	#include <specularmap_fragment>
	#include <normal_fragment_begin>
	#include <normal_fragment_maps>
	#include <emissivemap_fragment>
	#include <lights_phong_fragment>
	#include <lights_fragment_begin>
	#include <lights_fragment_maps>
	#include <lights_fragment_end>
	#include <aomap_fragment>
	vec3 outgoingLight = reflectedLight.directDiffuse + reflectedLight.indirectDiffuse + reflectedLight.directSpecular + reflectedLight.indirectSpecular + totalEmissiveRadiance;
	#include <envmap_fragment>
	#include <opaque_fragment>
	#include <tonemapping_fragment>
	#include <colorspace_fragment>
	#include <fog_fragment>
	#include <premultiplied_alpha_fragment>
	#include <dithering_fragment>
}`;
  var B0 = `#define STANDARD
varying vec3 vViewPosition;
#ifdef USE_TRANSMISSION
	varying vec3 vWorldPosition;
#endif
#include <common>
#include <batching_pars_vertex>
#include <uv_pars_vertex>
#include <displacementmap_pars_vertex>
#include <color_pars_vertex>
#include <fog_pars_vertex>
#include <normal_pars_vertex>
#include <morphtarget_pars_vertex>
#include <skinning_pars_vertex>
#include <shadowmap_pars_vertex>
#include <logdepthbuf_pars_vertex>
#include <clipping_planes_pars_vertex>
void main() {
	#include <uv_vertex>
	#include <color_vertex>
	#include <morphinstance_vertex>
	#include <morphcolor_vertex>
	#include <batching_vertex>
	#include <beginnormal_vertex>
	#include <morphnormal_vertex>
	#include <skinbase_vertex>
	#include <skinnormal_vertex>
	#include <defaultnormal_vertex>
	#include <normal_vertex>
	#include <begin_vertex>
	#include <morphtarget_vertex>
	#include <skinning_vertex>
	#include <displacementmap_vertex>
	#include <project_vertex>
	#include <logdepthbuf_vertex>
	#include <clipping_planes_vertex>
	vViewPosition = - mvPosition.xyz;
	#include <worldpos_vertex>
	#include <shadowmap_vertex>
	#include <fog_vertex>
#ifdef USE_TRANSMISSION
	vWorldPosition = worldPosition.xyz;
#endif
}`;
  var z0 = `#define STANDARD
#ifdef PHYSICAL
	#define IOR
	#define USE_SPECULAR
#endif
uniform vec3 diffuse;
uniform vec3 emissive;
uniform float roughness;
uniform float metalness;
uniform float opacity;
#ifdef IOR
	uniform float ior;
#endif
#ifdef USE_SPECULAR
	uniform float specularIntensity;
	uniform vec3 specularColor;
	#ifdef USE_SPECULAR_COLORMAP
		uniform sampler2D specularColorMap;
	#endif
	#ifdef USE_SPECULAR_INTENSITYMAP
		uniform sampler2D specularIntensityMap;
	#endif
#endif
#ifdef USE_CLEARCOAT
	uniform float clearcoat;
	uniform float clearcoatRoughness;
#endif
#ifdef USE_DISPERSION
	uniform float dispersion;
#endif
#ifdef USE_IRIDESCENCE
	uniform float iridescence;
	uniform float iridescenceIOR;
	uniform float iridescenceThicknessMinimum;
	uniform float iridescenceThicknessMaximum;
#endif
#ifdef USE_SHEEN
	uniform vec3 sheenColor;
	uniform float sheenRoughness;
	#ifdef USE_SHEEN_COLORMAP
		uniform sampler2D sheenColorMap;
	#endif
	#ifdef USE_SHEEN_ROUGHNESSMAP
		uniform sampler2D sheenRoughnessMap;
	#endif
#endif
#ifdef USE_ANISOTROPY
	uniform vec2 anisotropyVector;
	#ifdef USE_ANISOTROPYMAP
		uniform sampler2D anisotropyMap;
	#endif
#endif
varying vec3 vViewPosition;
#include <common>
#include <packing>
#include <dithering_pars_fragment>
#include <color_pars_fragment>
#include <uv_pars_fragment>
#include <map_pars_fragment>
#include <alphamap_pars_fragment>
#include <alphatest_pars_fragment>
#include <alphahash_pars_fragment>
#include <aomap_pars_fragment>
#include <lightmap_pars_fragment>
#include <emissivemap_pars_fragment>
#include <iridescence_fragment>
#include <cube_uv_reflection_fragment>
#include <envmap_common_pars_fragment>
#include <envmap_physical_pars_fragment>
#include <fog_pars_fragment>
#include <lights_pars_begin>
#include <normal_pars_fragment>
#include <lights_physical_pars_fragment>
#include <transmission_pars_fragment>
#include <shadowmap_pars_fragment>
#include <bumpmap_pars_fragment>
#include <normalmap_pars_fragment>
#include <clearcoat_pars_fragment>
#include <iridescence_pars_fragment>
#include <roughnessmap_pars_fragment>
#include <metalnessmap_pars_fragment>
#include <logdepthbuf_pars_fragment>
#include <clipping_planes_pars_fragment>
void main() {
	vec4 diffuseColor = vec4( diffuse, opacity );
	#include <clipping_planes_fragment>
	ReflectedLight reflectedLight = ReflectedLight( vec3( 0.0 ), vec3( 0.0 ), vec3( 0.0 ), vec3( 0.0 ) );
	vec3 totalEmissiveRadiance = emissive;
	#include <logdepthbuf_fragment>
	#include <map_fragment>
	#include <color_fragment>
	#include <alphamap_fragment>
	#include <alphatest_fragment>
	#include <alphahash_fragment>
	#include <roughnessmap_fragment>
	#include <metalnessmap_fragment>
	#include <normal_fragment_begin>
	#include <normal_fragment_maps>
	#include <clearcoat_normal_fragment_begin>
	#include <clearcoat_normal_fragment_maps>
	#include <emissivemap_fragment>
	#include <lights_physical_fragment>
	#include <lights_fragment_begin>
	#include <lights_fragment_maps>
	#include <lights_fragment_end>
	#include <aomap_fragment>
	vec3 totalDiffuse = reflectedLight.directDiffuse + reflectedLight.indirectDiffuse;
	vec3 totalSpecular = reflectedLight.directSpecular + reflectedLight.indirectSpecular;
	#include <transmission_fragment>
	vec3 outgoingLight = totalDiffuse + totalSpecular + totalEmissiveRadiance;
	#ifdef USE_SHEEN
		float sheenEnergyComp = 1.0 - 0.157 * max3( material.sheenColor );
		outgoingLight = outgoingLight * sheenEnergyComp + sheenSpecularDirect + sheenSpecularIndirect;
	#endif
	#ifdef USE_CLEARCOAT
		float dotNVcc = saturate( dot( geometryClearcoatNormal, geometryViewDir ) );
		vec3 Fcc = F_Schlick( material.clearcoatF0, material.clearcoatF90, dotNVcc );
		outgoingLight = outgoingLight * ( 1.0 - material.clearcoat * Fcc ) + ( clearcoatSpecularDirect + clearcoatSpecularIndirect ) * material.clearcoat;
	#endif
	#include <opaque_fragment>
	#include <tonemapping_fragment>
	#include <colorspace_fragment>
	#include <fog_fragment>
	#include <premultiplied_alpha_fragment>
	#include <dithering_fragment>
}`;
  var k0 = `#define TOON
varying vec3 vViewPosition;
#include <common>
#include <batching_pars_vertex>
#include <uv_pars_vertex>
#include <displacementmap_pars_vertex>
#include <color_pars_vertex>
#include <fog_pars_vertex>
#include <normal_pars_vertex>
#include <morphtarget_pars_vertex>
#include <skinning_pars_vertex>
#include <shadowmap_pars_vertex>
#include <logdepthbuf_pars_vertex>
#include <clipping_planes_pars_vertex>
void main() {
	#include <uv_vertex>
	#include <color_vertex>
	#include <morphinstance_vertex>
	#include <morphcolor_vertex>
	#include <batching_vertex>
	#include <beginnormal_vertex>
	#include <morphnormal_vertex>
	#include <skinbase_vertex>
	#include <skinnormal_vertex>
	#include <defaultnormal_vertex>
	#include <normal_vertex>
	#include <begin_vertex>
	#include <morphtarget_vertex>
	#include <skinning_vertex>
	#include <displacementmap_vertex>
	#include <project_vertex>
	#include <logdepthbuf_vertex>
	#include <clipping_planes_vertex>
	vViewPosition = - mvPosition.xyz;
	#include <worldpos_vertex>
	#include <shadowmap_vertex>
	#include <fog_vertex>
}`;
  var V0 = `#define TOON
uniform vec3 diffuse;
uniform vec3 emissive;
uniform float opacity;
#include <common>
#include <packing>
#include <dithering_pars_fragment>
#include <color_pars_fragment>
#include <uv_pars_fragment>
#include <map_pars_fragment>
#include <alphamap_pars_fragment>
#include <alphatest_pars_fragment>
#include <alphahash_pars_fragment>
#include <aomap_pars_fragment>
#include <lightmap_pars_fragment>
#include <emissivemap_pars_fragment>
#include <gradientmap_pars_fragment>
#include <fog_pars_fragment>
#include <bsdfs>
#include <lights_pars_begin>
#include <normal_pars_fragment>
#include <lights_toon_pars_fragment>
#include <shadowmap_pars_fragment>
#include <bumpmap_pars_fragment>
#include <normalmap_pars_fragment>
#include <logdepthbuf_pars_fragment>
#include <clipping_planes_pars_fragment>
void main() {
	vec4 diffuseColor = vec4( diffuse, opacity );
	#include <clipping_planes_fragment>
	ReflectedLight reflectedLight = ReflectedLight( vec3( 0.0 ), vec3( 0.0 ), vec3( 0.0 ), vec3( 0.0 ) );
	vec3 totalEmissiveRadiance = emissive;
	#include <logdepthbuf_fragment>
	#include <map_fragment>
	#include <color_fragment>
	#include <alphamap_fragment>
	#include <alphatest_fragment>
	#include <alphahash_fragment>
	#include <normal_fragment_begin>
	#include <normal_fragment_maps>
	#include <emissivemap_fragment>
	#include <lights_toon_fragment>
	#include <lights_fragment_begin>
	#include <lights_fragment_maps>
	#include <lights_fragment_end>
	#include <aomap_fragment>
	vec3 outgoingLight = reflectedLight.directDiffuse + reflectedLight.indirectDiffuse + totalEmissiveRadiance;
	#include <opaque_fragment>
	#include <tonemapping_fragment>
	#include <colorspace_fragment>
	#include <fog_fragment>
	#include <premultiplied_alpha_fragment>
	#include <dithering_fragment>
}`;
  var H0 = `uniform float size;
uniform float scale;
#include <common>
#include <color_pars_vertex>
#include <fog_pars_vertex>
#include <morphtarget_pars_vertex>
#include <logdepthbuf_pars_vertex>
#include <clipping_planes_pars_vertex>
#ifdef USE_POINTS_UV
	varying vec2 vUv;
	uniform mat3 uvTransform;
#endif
void main() {
	#ifdef USE_POINTS_UV
		vUv = ( uvTransform * vec3( uv, 1 ) ).xy;
	#endif
	#include <color_vertex>
	#include <morphinstance_vertex>
	#include <morphcolor_vertex>
	#include <begin_vertex>
	#include <morphtarget_vertex>
	#include <project_vertex>
	gl_PointSize = size;
	#ifdef USE_SIZEATTENUATION
		bool isPerspective = isPerspectiveMatrix( projectionMatrix );
		if ( isPerspective ) gl_PointSize *= ( scale / - mvPosition.z );
	#endif
	#include <logdepthbuf_vertex>
	#include <clipping_planes_vertex>
	#include <worldpos_vertex>
	#include <fog_vertex>
}`;
  var G0 = `uniform vec3 diffuse;
uniform float opacity;
#include <common>
#include <color_pars_fragment>
#include <map_particle_pars_fragment>
#include <alphatest_pars_fragment>
#include <alphahash_pars_fragment>
#include <fog_pars_fragment>
#include <logdepthbuf_pars_fragment>
#include <clipping_planes_pars_fragment>
void main() {
	vec4 diffuseColor = vec4( diffuse, opacity );
	#include <clipping_planes_fragment>
	vec3 outgoingLight = vec3( 0.0 );
	#include <logdepthbuf_fragment>
	#include <map_particle_fragment>
	#include <color_fragment>
	#include <alphatest_fragment>
	#include <alphahash_fragment>
	outgoingLight = diffuseColor.rgb;
	#include <opaque_fragment>
	#include <tonemapping_fragment>
	#include <colorspace_fragment>
	#include <fog_fragment>
	#include <premultiplied_alpha_fragment>
}`;
  var W0 = `#include <common>
#include <batching_pars_vertex>
#include <fog_pars_vertex>
#include <morphtarget_pars_vertex>
#include <skinning_pars_vertex>
#include <logdepthbuf_pars_vertex>
#include <shadowmap_pars_vertex>
void main() {
	#include <batching_vertex>
	#include <beginnormal_vertex>
	#include <morphinstance_vertex>
	#include <morphnormal_vertex>
	#include <skinbase_vertex>
	#include <skinnormal_vertex>
	#include <defaultnormal_vertex>
	#include <begin_vertex>
	#include <morphtarget_vertex>
	#include <skinning_vertex>
	#include <project_vertex>
	#include <logdepthbuf_vertex>
	#include <worldpos_vertex>
	#include <shadowmap_vertex>
	#include <fog_vertex>
}`;
  var X0 = `uniform vec3 color;
uniform float opacity;
#include <common>
#include <packing>
#include <fog_pars_fragment>
#include <bsdfs>
#include <lights_pars_begin>
#include <logdepthbuf_pars_fragment>
#include <shadowmap_pars_fragment>
#include <shadowmask_pars_fragment>
void main() {
	#include <logdepthbuf_fragment>
	gl_FragColor = vec4( color, opacity * ( 1.0 - getShadowMask() ) );
	#include <tonemapping_fragment>
	#include <colorspace_fragment>
	#include <fog_fragment>
}`;
  var q0 = `uniform float rotation;
uniform vec2 center;
#include <common>
#include <uv_pars_vertex>
#include <fog_pars_vertex>
#include <logdepthbuf_pars_vertex>
#include <clipping_planes_pars_vertex>
void main() {
	#include <uv_vertex>
	vec4 mvPosition = modelViewMatrix[ 3 ];
	vec2 scale = vec2( length( modelMatrix[ 0 ].xyz ), length( modelMatrix[ 1 ].xyz ) );
	#ifndef USE_SIZEATTENUATION
		bool isPerspective = isPerspectiveMatrix( projectionMatrix );
		if ( isPerspective ) scale *= - mvPosition.z;
	#endif
	vec2 alignedPosition = ( position.xy - ( center - vec2( 0.5 ) ) ) * scale;
	vec2 rotatedPosition;
	rotatedPosition.x = cos( rotation ) * alignedPosition.x - sin( rotation ) * alignedPosition.y;
	rotatedPosition.y = sin( rotation ) * alignedPosition.x + cos( rotation ) * alignedPosition.y;
	mvPosition.xy += rotatedPosition;
	gl_Position = projectionMatrix * mvPosition;
	#include <logdepthbuf_vertex>
	#include <clipping_planes_vertex>
	#include <fog_vertex>
}`;
  var Y0 = `uniform vec3 diffuse;
uniform float opacity;
#include <common>
#include <uv_pars_fragment>
#include <map_pars_fragment>
#include <alphamap_pars_fragment>
#include <alphatest_pars_fragment>
#include <alphahash_pars_fragment>
#include <fog_pars_fragment>
#include <logdepthbuf_pars_fragment>
#include <clipping_planes_pars_fragment>
void main() {
	vec4 diffuseColor = vec4( diffuse, opacity );
	#include <clipping_planes_fragment>
	vec3 outgoingLight = vec3( 0.0 );
	#include <logdepthbuf_fragment>
	#include <map_fragment>
	#include <alphamap_fragment>
	#include <alphatest_fragment>
	#include <alphahash_fragment>
	outgoingLight = diffuseColor.rgb;
	#include <opaque_fragment>
	#include <tonemapping_fragment>
	#include <colorspace_fragment>
	#include <fog_fragment>
}`;
  var Jt = { alphahash_fragment: m_, alphahash_pars_fragment: g_, alphamap_fragment: __, alphamap_pars_fragment: x_, alphatest_fragment: v_, alphatest_pars_fragment: y_, aomap_fragment: M_, aomap_pars_fragment: S_, batching_pars_vertex: b_, batching_vertex: E_, begin_vertex: T_, beginnormal_vertex: A_, bsdfs: w_, iridescence_fragment: C_, bumpmap_pars_fragment: R_, clipping_planes_fragment: I_, clipping_planes_pars_fragment: P_, clipping_planes_pars_vertex: L_, clipping_planes_vertex: D_, color_fragment: U_, color_pars_fragment: N_, color_pars_vertex: F_, color_vertex: O_, common: B_, cube_uv_reflection_fragment: z_, defaultnormal_vertex: k_, displacementmap_pars_vertex: V_, displacementmap_vertex: H_, emissivemap_fragment: G_, emissivemap_pars_fragment: W_, colorspace_fragment: X_, colorspace_pars_fragment: q_, envmap_fragment: Y_, envmap_common_pars_fragment: Z_, envmap_pars_fragment: J_, envmap_pars_vertex: $_, envmap_physical_pars_fragment: ox, envmap_vertex: K_, fog_vertex: Q_, fog_pars_vertex: j_, fog_fragment: tx, fog_pars_fragment: ex, gradientmap_pars_fragment: nx, lightmap_pars_fragment: ix, lights_lambert_fragment: sx, lights_lambert_pars_fragment: rx, lights_pars_begin: ax, lights_toon_fragment: lx, lights_toon_pars_fragment: cx, lights_phong_fragment: hx, lights_phong_pars_fragment: ux, lights_physical_fragment: dx, lights_physical_pars_fragment: fx, lights_fragment_begin: px, lights_fragment_maps: mx, lights_fragment_end: gx, logdepthbuf_fragment: _x, logdepthbuf_pars_fragment: xx, logdepthbuf_pars_vertex: vx, logdepthbuf_vertex: yx, map_fragment: Mx, map_pars_fragment: Sx, map_particle_fragment: bx, map_particle_pars_fragment: Ex, metalnessmap_fragment: Tx, metalnessmap_pars_fragment: Ax, morphinstance_vertex: wx, morphcolor_vertex: Cx, morphnormal_vertex: Rx, morphtarget_pars_vertex: Ix, morphtarget_vertex: Px, normal_fragment_begin: Lx, normal_fragment_maps: Dx, normal_pars_fragment: Ux, normal_pars_vertex: Nx, normal_vertex: Fx, normalmap_pars_fragment: Ox, clearcoat_normal_fragment_begin: Bx, clearcoat_normal_fragment_maps: zx, clearcoat_pars_fragment: kx, iridescence_pars_fragment: Vx, opaque_fragment: Hx, packing: Gx, premultiplied_alpha_fragment: Wx, project_vertex: Xx, dithering_fragment: qx, dithering_pars_fragment: Yx, roughnessmap_fragment: Zx, roughnessmap_pars_fragment: Jx, shadowmap_pars_fragment: $x, shadowmap_pars_vertex: Kx, shadowmap_vertex: Qx, shadowmask_pars_fragment: jx, skinbase_vertex: t0, skinning_pars_vertex: e0, skinning_vertex: n0, skinnormal_vertex: i0, specularmap_fragment: s0, specularmap_pars_fragment: r0, tonemapping_fragment: a0, tonemapping_pars_fragment: o0, transmission_fragment: l0, transmission_pars_fragment: c0, uv_pars_fragment: h0, uv_pars_vertex: u0, uv_vertex: d0, worldpos_vertex: f0, background_vert: p0, background_frag: m0, backgroundCube_vert: g0, backgroundCube_frag: _0, cube_vert: x0, cube_frag: v0, depth_vert: y0, depth_frag: M0, distanceRGBA_vert: S0, distanceRGBA_frag: b0, equirect_vert: E0, equirect_frag: T0, linedashed_vert: A0, linedashed_frag: w0, meshbasic_vert: C0, meshbasic_frag: R0, meshlambert_vert: I0, meshlambert_frag: P0, meshmatcap_vert: L0, meshmatcap_frag: D0, meshnormal_vert: U0, meshnormal_frag: N0, meshphong_vert: F0, meshphong_frag: O0, meshphysical_vert: B0, meshphysical_frag: z0, meshtoon_vert: k0, meshtoon_frag: V0, points_vert: H0, points_frag: G0, shadow_vert: W0, shadow_frag: X0, sprite_vert: q0, sprite_frag: Y0 };
  var ut = { common: { diffuse: { value: new mt(16777215) }, opacity: { value: 1 }, map: { value: null }, mapTransform: { value: new Gt }, alphaMap: { value: null }, alphaMapTransform: { value: new Gt }, alphaTest: { value: 0 } }, specularmap: { specularMap: { value: null }, specularMapTransform: { value: new Gt } }, envmap: { envMap: { value: null }, envMapRotation: { value: new Gt }, flipEnvMap: { value: -1 }, reflectivity: { value: 1 }, ior: { value: 1.5 }, refractionRatio: { value: 0.98 } }, aomap: { aoMap: { value: null }, aoMapIntensity: { value: 1 }, aoMapTransform: { value: new Gt } }, lightmap: { lightMap: { value: null }, lightMapIntensity: { value: 1 }, lightMapTransform: { value: new Gt } }, bumpmap: { bumpMap: { value: null }, bumpMapTransform: { value: new Gt }, bumpScale: { value: 1 } }, normalmap: { normalMap: { value: null }, normalMapTransform: { value: new Gt }, normalScale: { value: new $(1, 1) } }, displacementmap: { displacementMap: { value: null }, displacementMapTransform: { value: new Gt }, displacementScale: { value: 1 }, displacementBias: { value: 0 } }, emissivemap: { emissiveMap: { value: null }, emissiveMapTransform: { value: new Gt } }, metalnessmap: { metalnessMap: { value: null }, metalnessMapTransform: { value: new Gt } }, roughnessmap: { roughnessMap: { value: null }, roughnessMapTransform: { value: new Gt } }, gradientmap: { gradientMap: { value: null } }, fog: { fogDensity: { value: 0.00025 }, fogNear: { value: 1 }, fogFar: { value: 2000 }, fogColor: { value: new mt(16777215) } }, lights: { ambientLightColor: { value: [] }, lightProbe: { value: [] }, directionalLights: { value: [], properties: { direction: {}, color: {} } }, directionalLightShadows: { value: [], properties: { shadowIntensity: 1, shadowBias: {}, shadowNormalBias: {}, shadowRadius: {}, shadowMapSize: {} } }, directionalShadowMap: { value: [] }, directionalShadowMatrix: { value: [] }, spotLights: { value: [], properties: { color: {}, position: {}, direction: {}, distance: {}, coneCos: {}, penumbraCos: {}, decay: {} } }, spotLightShadows: { value: [], properties: { shadowIntensity: 1, shadowBias: {}, shadowNormalBias: {}, shadowRadius: {}, shadowMapSize: {} } }, spotLightMap: { value: [] }, spotShadowMap: { value: [] }, spotLightMatrix: { value: [] }, pointLights: { value: [], properties: { color: {}, position: {}, decay: {}, distance: {} } }, pointLightShadows: { value: [], properties: { shadowIntensity: 1, shadowBias: {}, shadowNormalBias: {}, shadowRadius: {}, shadowMapSize: {}, shadowCameraNear: {}, shadowCameraFar: {} } }, pointShadowMap: { value: [] }, pointShadowMatrix: { value: [] }, hemisphereLights: { value: [], properties: { direction: {}, skyColor: {}, groundColor: {} } }, rectAreaLights: { value: [], properties: { color: {}, position: {}, width: {}, height: {} } }, ltc_1: { value: null }, ltc_2: { value: null } }, points: { diffuse: { value: new mt(16777215) }, opacity: { value: 1 }, size: { value: 1 }, scale: { value: 1 }, map: { value: null }, alphaMap: { value: null }, alphaMapTransform: { value: new Gt }, alphaTest: { value: 0 }, uvTransform: { value: new Gt } }, sprite: { diffuse: { value: new mt(16777215) }, opacity: { value: 1 }, center: { value: new $(0.5, 0.5) }, rotation: { value: 0 }, map: { value: null }, mapTransform: { value: new Gt }, alphaMap: { value: null }, alphaMapTransform: { value: new Gt }, alphaTest: { value: 0 } } };
  var Pn = { basic: { uniforms: Fe([ut.common, ut.specularmap, ut.envmap, ut.aomap, ut.lightmap, ut.fog]), vertexShader: Jt.meshbasic_vert, fragmentShader: Jt.meshbasic_frag }, lambert: { uniforms: Fe([ut.common, ut.specularmap, ut.envmap, ut.aomap, ut.lightmap, ut.emissivemap, ut.bumpmap, ut.normalmap, ut.displacementmap, ut.fog, ut.lights, { emissive: { value: new mt(0) } }]), vertexShader: Jt.meshlambert_vert, fragmentShader: Jt.meshlambert_frag }, phong: { uniforms: Fe([ut.common, ut.specularmap, ut.envmap, ut.aomap, ut.lightmap, ut.emissivemap, ut.bumpmap, ut.normalmap, ut.displacementmap, ut.fog, ut.lights, { emissive: { value: new mt(0) }, specular: { value: new mt(1118481) }, shininess: { value: 30 } }]), vertexShader: Jt.meshphong_vert, fragmentShader: Jt.meshphong_frag }, standard: { uniforms: Fe([ut.common, ut.envmap, ut.aomap, ut.lightmap, ut.emissivemap, ut.bumpmap, ut.normalmap, ut.displacementmap, ut.roughnessmap, ut.metalnessmap, ut.fog, ut.lights, { emissive: { value: new mt(0) }, roughness: { value: 1 }, metalness: { value: 0 }, envMapIntensity: { value: 1 } }]), vertexShader: Jt.meshphysical_vert, fragmentShader: Jt.meshphysical_frag }, toon: { uniforms: Fe([ut.common, ut.aomap, ut.lightmap, ut.emissivemap, ut.bumpmap, ut.normalmap, ut.displacementmap, ut.gradientmap, ut.fog, ut.lights, { emissive: { value: new mt(0) } }]), vertexShader: Jt.meshtoon_vert, fragmentShader: Jt.meshtoon_frag }, matcap: { uniforms: Fe([ut.common, ut.bumpmap, ut.normalmap, ut.displacementmap, ut.fog, { matcap: { value: null } }]), vertexShader: Jt.meshmatcap_vert, fragmentShader: Jt.meshmatcap_frag }, points: { uniforms: Fe([ut.points, ut.fog]), vertexShader: Jt.points_vert, fragmentShader: Jt.points_frag }, dashed: { uniforms: Fe([ut.common, ut.fog, { scale: { value: 1 }, dashSize: { value: 1 }, totalSize: { value: 2 } }]), vertexShader: Jt.linedashed_vert, fragmentShader: Jt.linedashed_frag }, depth: { uniforms: Fe([ut.common, ut.displacementmap]), vertexShader: Jt.depth_vert, fragmentShader: Jt.depth_frag }, normal: { uniforms: Fe([ut.common, ut.bumpmap, ut.normalmap, ut.displacementmap, { opacity: { value: 1 } }]), vertexShader: Jt.meshnormal_vert, fragmentShader: Jt.meshnormal_frag }, sprite: { uniforms: Fe([ut.sprite, ut.fog]), vertexShader: Jt.sprite_vert, fragmentShader: Jt.sprite_frag }, background: { uniforms: { uvTransform: { value: new Gt }, t2D: { value: null }, backgroundIntensity: { value: 1 } }, vertexShader: Jt.background_vert, fragmentShader: Jt.background_frag }, backgroundCube: { uniforms: { envMap: { value: null }, flipEnvMap: { value: -1 }, backgroundBlurriness: { value: 0 }, backgroundIntensity: { value: 1 }, backgroundRotation: { value: new Gt } }, vertexShader: Jt.backgroundCube_vert, fragmentShader: Jt.backgroundCube_frag }, cube: { uniforms: { tCube: { value: null }, tFlip: { value: -1 }, opacity: { value: 1 } }, vertexShader: Jt.cube_vert, fragmentShader: Jt.cube_frag }, equirect: { uniforms: { tEquirect: { value: null } }, vertexShader: Jt.equirect_vert, fragmentShader: Jt.equirect_frag }, distanceRGBA: { uniforms: Fe([ut.common, ut.displacementmap, { referencePosition: { value: new w }, nearDistance: { value: 1 }, farDistance: { value: 1000 } }]), vertexShader: Jt.distanceRGBA_vert, fragmentShader: Jt.distanceRGBA_frag }, shadow: { uniforms: Fe([ut.lights, ut.fog, { color: { value: new mt(0) }, opacity: { value: 1 } }]), vertexShader: Jt.shadow_vert, fragmentShader: Jt.shadow_frag } };
  Pn.physical = { uniforms: Fe([Pn.standard.uniforms, { clearcoat: { value: 0 }, clearcoatMap: { value: null }, clearcoatMapTransform: { value: new Gt }, clearcoatNormalMap: { value: null }, clearcoatNormalMapTransform: { value: new Gt }, clearcoatNormalScale: { value: new $(1, 1) }, clearcoatRoughness: { value: 0 }, clearcoatRoughnessMap: { value: null }, clearcoatRoughnessMapTransform: { value: new Gt }, dispersion: { value: 0 }, iridescence: { value: 0 }, iridescenceMap: { value: null }, iridescenceMapTransform: { value: new Gt }, iridescenceIOR: { value: 1.3 }, iridescenceThicknessMinimum: { value: 100 }, iridescenceThicknessMaximum: { value: 400 }, iridescenceThicknessMap: { value: null }, iridescenceThicknessMapTransform: { value: new Gt }, sheen: { value: 0 }, sheenColor: { value: new mt(0) }, sheenColorMap: { value: null }, sheenColorMapTransform: { value: new Gt }, sheenRoughness: { value: 1 }, sheenRoughnessMap: { value: null }, sheenRoughnessMapTransform: { value: new Gt }, transmission: { value: 0 }, transmissionMap: { value: null }, transmissionMapTransform: { value: new Gt }, transmissionSamplerSize: { value: new $ }, transmissionSamplerMap: { value: null }, thickness: { value: 0 }, thicknessMap: { value: null }, thicknessMapTransform: { value: new Gt }, attenuationDistance: { value: 0 }, attenuationColor: { value: new mt(0) }, specularColor: { value: new mt(1, 1, 1) }, specularColorMap: { value: null }, specularColorMapTransform: { value: new Gt }, specularIntensity: { value: 1 }, specularIntensityMap: { value: null }, specularIntensityMapTransform: { value: new Gt }, anisotropyVector: { value: new $ }, anisotropyMap: { value: null }, anisotropyMapTransform: { value: new Gt } }]), vertexShader: Jt.meshphysical_vert, fragmentShader: Jt.meshphysical_frag };
  var ql = { r: 0, b: 0, g: 0 };
  var qi = new je;
  var Z0 = new Ft;
  function J0(s34, t, e, n, i, r, a) {
    let o = new mt(0), l = r === true ? 0 : 1, c, h, u = null, d = 0, f = null;
    function m(v) {
      let x = v.isScene === true ? v.background : null;
      return x && x.isTexture && (x = (v.backgroundBlurriness > 0 ? e : t).get(x)), x;
    }
    function _(v) {
      let x = false, R = m(v);
      R === null ? p(o, l) : R && R.isColor && (p(R, 1), x = true);
      let T = s34.xr.getEnvironmentBlendMode();
      T === "additive" ? n.buffers.color.setClear(0, 0, 0, 1, a) : T === "alpha-blend" && n.buffers.color.setClear(0, 0, 0, 0, a), (s34.autoClear || x) && (n.buffers.depth.setTest(true), n.buffers.depth.setMask(true), n.buffers.color.setMask(true), s34.clear(s34.autoClearColor, s34.autoClearDepth, s34.autoClearStencil));
    }
    function g(v, x) {
      let R = m(x);
      R && (R.isCubeTexture || R.mapping === Ps) ? (h === undefined && (h = new _e(new Ni(1, 1, 1), new tn({ name: "BackgroundCubeMaterial", uniforms: Xi(Pn.backgroundCube.uniforms), vertexShader: Pn.backgroundCube.vertexShader, fragmentShader: Pn.backgroundCube.fragmentShader, side: Ve, depthTest: false, depthWrite: false, fog: false, allowOverride: false })), h.geometry.deleteAttribute("normal"), h.geometry.deleteAttribute("uv"), h.onBeforeRender = function(T, I, P) {
        this.matrixWorld.copyPosition(P.matrixWorld);
      }, Object.defineProperty(h.material, "envMap", { get: function() {
        return this.uniforms.envMap.value;
      } }), i.update(h)), qi.copy(x.backgroundRotation), qi.x *= -1, qi.y *= -1, qi.z *= -1, R.isCubeTexture && R.isRenderTargetTexture === false && (qi.y *= -1, qi.z *= -1), h.material.uniforms.envMap.value = R, h.material.uniforms.flipEnvMap.value = R.isCubeTexture && R.isRenderTargetTexture === false ? -1 : 1, h.material.uniforms.backgroundBlurriness.value = x.backgroundBlurriness, h.material.uniforms.backgroundIntensity.value = x.backgroundIntensity, h.material.uniforms.backgroundRotation.value.setFromMatrix4(Z0.makeRotationFromEuler(qi)), h.material.toneMapped = Qt.getTransfer(R.colorSpace) !== ae, (u !== R || d !== R.version || f !== s34.toneMapping) && (h.material.needsUpdate = true, u = R, d = R.version, f = s34.toneMapping), h.layers.enableAll(), v.unshift(h, h.geometry, h.material, 0, 0, null)) : R && R.isTexture && (c === undefined && (c = new _e(new Rs(2, 2), new tn({ name: "BackgroundMaterial", uniforms: Xi(Pn.background.uniforms), vertexShader: Pn.background.vertexShader, fragmentShader: Pn.background.fragmentShader, side: Hn, depthTest: false, depthWrite: false, fog: false, allowOverride: false })), c.geometry.deleteAttribute("normal"), Object.defineProperty(c.material, "map", { get: function() {
        return this.uniforms.t2D.value;
      } }), i.update(c)), c.material.uniforms.t2D.value = R, c.material.uniforms.backgroundIntensity.value = x.backgroundIntensity, c.material.toneMapped = Qt.getTransfer(R.colorSpace) !== ae, R.matrixAutoUpdate === true && R.updateMatrix(), c.material.uniforms.uvTransform.value.copy(R.matrix), (u !== R || d !== R.version || f !== s34.toneMapping) && (c.material.needsUpdate = true, u = R, d = R.version, f = s34.toneMapping), c.layers.enableAll(), v.unshift(c, c.geometry, c.material, 0, 0, null));
    }
    function p(v, x) {
      v.getRGB(ql, gu(s34)), n.buffers.color.setClear(ql.r, ql.g, ql.b, x, a);
    }
    function y() {
      h !== undefined && (h.geometry.dispose(), h.material.dispose(), h = undefined), c !== undefined && (c.geometry.dispose(), c.material.dispose(), c = undefined);
    }
    return { getClearColor: function() {
      return o;
    }, setClearColor: function(v, x = 1) {
      o.set(v), l = x, p(o, l);
    }, getClearAlpha: function() {
      return l;
    }, setClearAlpha: function(v) {
      l = v, p(o, l);
    }, render: _, addToRenderList: g, dispose: y };
  }
  function $0(s34, t) {
    let e = s34.getParameter(s34.MAX_VERTEX_ATTRIBS), n = {}, i = d(null), r = i, a = false;
    function o(M, L, B, O, V) {
      let Z = false, H = u(O, B, L);
      r !== H && (r = H, c(r.object)), Z = f(M, O, B, V), Z && m(M, O, B, V), V !== null && t.update(V, s34.ELEMENT_ARRAY_BUFFER), (Z || a) && (a = false, x(M, L, B, O), V !== null && s34.bindBuffer(s34.ELEMENT_ARRAY_BUFFER, t.get(V).buffer));
    }
    function l() {
      return s34.createVertexArray();
    }
    function c(M) {
      return s34.bindVertexArray(M);
    }
    function h(M) {
      return s34.deleteVertexArray(M);
    }
    function u(M, L, B) {
      let O = B.wireframe === true, V = n[M.id];
      V === undefined && (V = {}, n[M.id] = V);
      let Z = V[L.id];
      Z === undefined && (Z = {}, V[L.id] = Z);
      let H = Z[O];
      return H === undefined && (H = d(l()), Z[O] = H), H;
    }
    function d(M) {
      let L = [], B = [], O = [];
      for (let V = 0;V < e; V++)
        L[V] = 0, B[V] = 0, O[V] = 0;
      return { geometry: null, program: null, wireframe: false, newAttributes: L, enabledAttributes: B, attributeDivisors: O, object: M, attributes: {}, index: null };
    }
    function f(M, L, B, O) {
      let V = r.attributes, Z = L.attributes, H = 0, et = B.getAttributes();
      for (let G in et)
        if (et[G].location >= 0) {
          let gt = V[G], bt = Z[G];
          if (bt === undefined && (G === "instanceMatrix" && M.instanceMatrix && (bt = M.instanceMatrix), G === "instanceColor" && M.instanceColor && (bt = M.instanceColor)), gt === undefined || gt.attribute !== bt || bt && gt.data !== bt.data)
            return true;
          H++;
        }
      return r.attributesNum !== H || r.index !== O;
    }
    function m(M, L, B, O) {
      let V = {}, Z = L.attributes, H = 0, et = B.getAttributes();
      for (let G in et)
        if (et[G].location >= 0) {
          let gt = Z[G];
          gt === undefined && (G === "instanceMatrix" && M.instanceMatrix && (gt = M.instanceMatrix), G === "instanceColor" && M.instanceColor && (gt = M.instanceColor));
          let bt = {};
          bt.attribute = gt, gt && gt.data && (bt.data = gt.data), V[G] = bt, H++;
        }
      r.attributes = V, r.attributesNum = H, r.index = O;
    }
    function _() {
      let M = r.newAttributes;
      for (let L = 0, B = M.length;L < B; L++)
        M[L] = 0;
    }
    function g(M) {
      p(M, 0);
    }
    function p(M, L) {
      let { newAttributes: B, enabledAttributes: O, attributeDivisors: V } = r;
      B[M] = 1, O[M] === 0 && (s34.enableVertexAttribArray(M), O[M] = 1), V[M] !== L && (s34.vertexAttribDivisor(M, L), V[M] = L);
    }
    function y() {
      let { newAttributes: M, enabledAttributes: L } = r;
      for (let B = 0, O = L.length;B < O; B++)
        L[B] !== M[B] && (s34.disableVertexAttribArray(B), L[B] = 0);
    }
    function v(M, L, B, O, V, Z, H) {
      H === true ? s34.vertexAttribIPointer(M, L, B, V, Z) : s34.vertexAttribPointer(M, L, B, O, V, Z);
    }
    function x(M, L, B, O) {
      _();
      let V = O.attributes, Z = B.getAttributes(), H = L.defaultAttributeValues;
      for (let et in Z) {
        let G = Z[et];
        if (G.location >= 0) {
          let lt = V[et];
          if (lt === undefined && (et === "instanceMatrix" && M.instanceMatrix && (lt = M.instanceMatrix), et === "instanceColor" && M.instanceColor && (lt = M.instanceColor)), lt !== undefined) {
            let { normalized: gt, itemSize: bt } = lt, Wt = t.get(lt);
            if (Wt === undefined)
              continue;
            let { buffer: Kt, type: q, bytesPerElement: rt } = Wt, Rt = q === s34.INT || q === s34.UNSIGNED_INT || lt.gpuType === dl;
            if (lt.isInterleavedBufferAttribute) {
              let pt = lt.data, It = pt.stride, Yt = lt.offset;
              if (pt.isInstancedInterleavedBuffer) {
                for (let Lt = 0;Lt < G.locationSize; Lt++)
                  p(G.location + Lt, pt.meshPerAttribute);
                M.isInstancedMesh !== true && O._maxInstanceCount === undefined && (O._maxInstanceCount = pt.meshPerAttribute * pt.count);
              } else
                for (let Lt = 0;Lt < G.locationSize; Lt++)
                  g(G.location + Lt);
              s34.bindBuffer(s34.ARRAY_BUFFER, Kt);
              for (let Lt = 0;Lt < G.locationSize; Lt++)
                v(G.location + Lt, bt / G.locationSize, q, gt, It * rt, (Yt + bt / G.locationSize * Lt) * rt, Rt);
            } else {
              if (lt.isInstancedBufferAttribute) {
                for (let pt = 0;pt < G.locationSize; pt++)
                  p(G.location + pt, lt.meshPerAttribute);
                M.isInstancedMesh !== true && O._maxInstanceCount === undefined && (O._maxInstanceCount = lt.meshPerAttribute * lt.count);
              } else
                for (let pt = 0;pt < G.locationSize; pt++)
                  g(G.location + pt);
              s34.bindBuffer(s34.ARRAY_BUFFER, Kt);
              for (let pt = 0;pt < G.locationSize; pt++)
                v(G.location + pt, bt / G.locationSize, q, gt, bt * rt, bt / G.locationSize * pt * rt, Rt);
            }
          } else if (H !== undefined) {
            let gt = H[et];
            if (gt !== undefined)
              switch (gt.length) {
                case 2:
                  s34.vertexAttrib2fv(G.location, gt);
                  break;
                case 3:
                  s34.vertexAttrib3fv(G.location, gt);
                  break;
                case 4:
                  s34.vertexAttrib4fv(G.location, gt);
                  break;
                default:
                  s34.vertexAttrib1fv(G.location, gt);
              }
          }
        }
      }
      y();
    }
    function R() {
      P();
      for (let M in n) {
        let L = n[M];
        for (let B in L) {
          let O = L[B];
          for (let V in O)
            h(O[V].object), delete O[V];
          delete L[B];
        }
        delete n[M];
      }
    }
    function T(M) {
      if (n[M.id] === undefined)
        return;
      let L = n[M.id];
      for (let B in L) {
        let O = L[B];
        for (let V in O)
          h(O[V].object), delete O[V];
        delete L[B];
      }
      delete n[M.id];
    }
    function I(M) {
      for (let L in n) {
        let B = n[L];
        if (B[M.id] === undefined)
          continue;
        let O = B[M.id];
        for (let V in O)
          h(O[V].object), delete O[V];
        delete B[M.id];
      }
    }
    function P() {
      b(), a = true, r !== i && (r = i, c(r.object));
    }
    function b() {
      i.geometry = null, i.program = null, i.wireframe = false;
    }
    return { setup: o, reset: P, resetDefaultState: b, dispose: R, releaseStatesOfGeometry: T, releaseStatesOfProgram: I, initAttributes: _, enableAttribute: g, disableUnusedAttributes: y };
  }
  function K0(s34, t, e) {
    let n;
    function i(c) {
      n = c;
    }
    function r(c, h) {
      s34.drawArrays(n, c, h), e.update(h, n, 1);
    }
    function a(c, h, u) {
      u !== 0 && (s34.drawArraysInstanced(n, c, h, u), e.update(h, n, u));
    }
    function o(c, h, u) {
      if (u === 0)
        return;
      t.get("WEBGL_multi_draw").multiDrawArraysWEBGL(n, c, 0, h, 0, u);
      let f = 0;
      for (let m = 0;m < u; m++)
        f += h[m];
      e.update(f, n, 1);
    }
    function l(c, h, u, d) {
      if (u === 0)
        return;
      let f = t.get("WEBGL_multi_draw");
      if (f === null)
        for (let m = 0;m < c.length; m++)
          a(c[m], h[m], d[m]);
      else {
        f.multiDrawArraysInstancedWEBGL(n, c, 0, h, 0, d, 0, u);
        let m = 0;
        for (let _ = 0;_ < u; _++)
          m += h[_] * d[_];
        e.update(m, n, 1);
      }
    }
    this.setMode = i, this.render = r, this.renderInstances = a, this.renderMultiDraw = o, this.renderMultiDrawInstances = l;
  }
  function Q0(s34, t, e, n) {
    let i;
    function r() {
      if (i !== undefined)
        return i;
      if (t.has("EXT_texture_filter_anisotropic") === true) {
        let I = t.get("EXT_texture_filter_anisotropic");
        i = s34.getParameter(I.MAX_TEXTURE_MAX_ANISOTROPY_EXT);
      } else
        i = 0;
      return i;
    }
    function a(I) {
      return !(I !== ke && n.convert(I) !== s34.getParameter(s34.IMPLEMENTATION_COLOR_READ_FORMAT));
    }
    function o(I) {
      let P = I === Us && (t.has("EXT_color_buffer_half_float") || t.has("EXT_color_buffer_float"));
      return !(I !== xn && n.convert(I) !== s34.getParameter(s34.IMPLEMENTATION_COLOR_READ_TYPE) && I !== qe && !P);
    }
    function l(I) {
      if (I === "highp") {
        if (s34.getShaderPrecisionFormat(s34.VERTEX_SHADER, s34.HIGH_FLOAT).precision > 0 && s34.getShaderPrecisionFormat(s34.FRAGMENT_SHADER, s34.HIGH_FLOAT).precision > 0)
          return "highp";
        I = "mediump";
      }
      return I === "mediump" && s34.getShaderPrecisionFormat(s34.VERTEX_SHADER, s34.MEDIUM_FLOAT).precision > 0 && s34.getShaderPrecisionFormat(s34.FRAGMENT_SHADER, s34.MEDIUM_FLOAT).precision > 0 ? "mediump" : "lowp";
    }
    let c = e.precision !== undefined ? e.precision : "highp", h = l(c);
    h !== c && (console.warn("THREE.WebGLRenderer:", c, "not supported, using", h, "instead."), c = h);
    let u = e.logarithmicDepthBuffer === true, d = e.reverseDepthBuffer === true && t.has("EXT_clip_control"), f = s34.getParameter(s34.MAX_TEXTURE_IMAGE_UNITS), m = s34.getParameter(s34.MAX_VERTEX_TEXTURE_IMAGE_UNITS), _ = s34.getParameter(s34.MAX_TEXTURE_SIZE), g = s34.getParameter(s34.MAX_CUBE_MAP_TEXTURE_SIZE), p = s34.getParameter(s34.MAX_VERTEX_ATTRIBS), y = s34.getParameter(s34.MAX_VERTEX_UNIFORM_VECTORS), v = s34.getParameter(s34.MAX_VARYING_VECTORS), x = s34.getParameter(s34.MAX_FRAGMENT_UNIFORM_VECTORS), R = m > 0, T = s34.getParameter(s34.MAX_SAMPLES);
    return { isWebGL2: true, getMaxAnisotropy: r, getMaxPrecision: l, textureFormatReadable: a, textureTypeReadable: o, precision: c, logarithmicDepthBuffer: u, reverseDepthBuffer: d, maxTextures: f, maxVertexTextures: m, maxTextureSize: _, maxCubemapSize: g, maxAttributes: p, maxVertexUniforms: y, maxVaryings: v, maxFragmentUniforms: x, vertexTextures: R, maxSamples: T };
  }
  function j0(s34) {
    let t = this, e = null, n = 0, i = false, r = false, a = new Mn, o = new Gt, l = { value: null, needsUpdate: false };
    this.uniform = l, this.numPlanes = 0, this.numIntersection = 0, this.init = function(u, d) {
      let f = u.length !== 0 || d || n !== 0 || i;
      return i = d, n = u.length, f;
    }, this.beginShadows = function() {
      r = true, h(null);
    }, this.endShadows = function() {
      r = false;
    }, this.setGlobalState = function(u, d) {
      e = h(u, d, 0);
    }, this.setState = function(u, d, f) {
      let { clippingPlanes: m, clipIntersection: _, clipShadows: g } = u, p = s34.get(u);
      if (!i || m === null || m.length === 0 || r && !g)
        r ? h(null) : c();
      else {
        let y = r ? 0 : n, v = y * 4, x = p.clippingState || null;
        l.value = x, x = h(m, d, v, f);
        for (let R = 0;R !== v; ++R)
          x[R] = e[R];
        p.clippingState = x, this.numIntersection = _ ? this.numPlanes : 0, this.numPlanes += y;
      }
    };
    function c() {
      l.value !== e && (l.value = e, l.needsUpdate = n > 0), t.numPlanes = n, t.numIntersection = 0;
    }
    function h(u, d, f, m) {
      let _ = u !== null ? u.length : 0, g = null;
      if (_ !== 0) {
        if (g = l.value, m !== true || g === null) {
          let p = f + _ * 4, y = d.matrixWorldInverse;
          o.getNormalMatrix(y), (g === null || g.length < p) && (g = new Float32Array(p));
          for (let v = 0, x = f;v !== _; ++v, x += 4)
            a.copy(u[v]).applyMatrix4(y, o), a.normal.toArray(g, x), g[x + 3] = a.constant;
        }
        l.value = g, l.needsUpdate = true;
      }
      return t.numPlanes = _, t.numIntersection = 0, g;
    }
  }
  function tv(s34) {
    let t = new WeakMap;
    function e(a, o) {
      return o === Vr ? a.mapping = Yn : o === Hr && (a.mapping = ci), a;
    }
    function n(a) {
      if (a && a.isTexture) {
        let o = a.mapping;
        if (o === Vr || o === Hr)
          if (t.has(a)) {
            let l = t.get(a).texture;
            return e(l, a.mapping);
          } else {
            let l = a.image;
            if (l && l.height > 0) {
              let c = new Ya(l.height);
              return c.fromEquirectangularTexture(s34, a), t.set(a, c), a.addEventListener("dispose", i), e(c.texture, a.mapping);
            } else
              return null;
          }
      }
      return a;
    }
    function i(a) {
      let o = a.target;
      o.removeEventListener("dispose", i);
      let l = t.get(o);
      l !== undefined && (t.delete(o), l.dispose());
    }
    function r() {
      t = new WeakMap;
    }
    return { get: n, dispose: r };
  }
  var Bs = 4;
  var ip = [0.125, 0.215, 0.35, 0.446, 0.526, 0.582];
  var Ji = 20;
  var Mu = new Is;
  var sp = new mt;
  var Su = null;
  var bu = 0;
  var Eu = 0;
  var Tu = false;
  var Zi = (1 + Math.sqrt(5)) / 2;
  var Os = 1 / Zi;
  var rp = [new w(-Zi, Os, 0), new w(Zi, Os, 0), new w(-Os, 0, Zi), new w(Os, 0, Zi), new w(0, Zi, -Os), new w(0, Zi, Os), new w(-1, 1, -1), new w(1, 1, -1), new w(-1, 1, 1), new w(1, 1, 1)];
  var ev = new w;
  var Jl = class {
    constructor(t) {
      this._renderer = t, this._pingPongRenderTarget = null, this._lodMax = 0, this._cubeSize = 0, this._lodPlanes = [], this._sizeLods = [], this._sigmas = [], this._blurMaterial = null, this._cubemapMaterial = null, this._equirectMaterial = null, this._compileMaterial(this._blurMaterial);
    }
    fromScene(t, e = 0, n = 0.1, i = 100, r = {}) {
      let { size: a = 256, position: o = ev } = r;
      Su = this._renderer.getRenderTarget(), bu = this._renderer.getActiveCubeFace(), Eu = this._renderer.getActiveMipmapLevel(), Tu = this._renderer.xr.enabled, this._renderer.xr.enabled = false, this._setSize(a);
      let l = this._allocateTargets();
      return l.depthBuffer = true, this._sceneToCubeUV(t, n, i, l, o), e > 0 && this._blur(l, 0, 0, e), this._applyPMREM(l), this._cleanup(l), l;
    }
    fromEquirectangular(t, e = null) {
      return this._fromTexture(t, e);
    }
    fromCubemap(t, e = null) {
      return this._fromTexture(t, e);
    }
    compileCubemapShader() {
      this._cubemapMaterial === null && (this._cubemapMaterial = lp(), this._compileMaterial(this._cubemapMaterial));
    }
    compileEquirectangularShader() {
      this._equirectMaterial === null && (this._equirectMaterial = op(), this._compileMaterial(this._equirectMaterial));
    }
    dispose() {
      this._dispose(), this._cubemapMaterial !== null && this._cubemapMaterial.dispose(), this._equirectMaterial !== null && this._equirectMaterial.dispose();
    }
    _setSize(t) {
      this._lodMax = Math.floor(Math.log2(t)), this._cubeSize = Math.pow(2, this._lodMax);
    }
    _dispose() {
      this._blurMaterial !== null && this._blurMaterial.dispose(), this._pingPongRenderTarget !== null && this._pingPongRenderTarget.dispose();
      for (let t = 0;t < this._lodPlanes.length; t++)
        this._lodPlanes[t].dispose();
    }
    _cleanup(t) {
      this._renderer.setRenderTarget(Su, bu, Eu), this._renderer.xr.enabled = Tu, t.scissorTest = false, Yl(t, 0, 0, t.width, t.height);
    }
    _fromTexture(t, e) {
      t.mapping === Yn || t.mapping === ci ? this._setSize(t.image.length === 0 ? 16 : t.image[0].width || t.image[0].image.width) : this._setSize(t.image.width / 4), Su = this._renderer.getRenderTarget(), bu = this._renderer.getActiveCubeFace(), Eu = this._renderer.getActiveMipmapLevel(), Tu = this._renderer.xr.enabled, this._renderer.xr.enabled = false;
      let n = e || this._allocateTargets();
      return this._textureToCubeUV(t, n), this._applyPMREM(n), this._cleanup(n), n;
    }
    _allocateTargets() {
      let t = 3 * Math.max(this._cubeSize, 112), e = 4 * this._cubeSize, n = { magFilter: Se, minFilter: Se, generateMipmaps: false, type: Us, format: ke, colorSpace: Li, depthBuffer: false }, i = ap(t, e, n);
      if (this._pingPongRenderTarget === null || this._pingPongRenderTarget.width !== t || this._pingPongRenderTarget.height !== e) {
        this._pingPongRenderTarget !== null && this._dispose(), this._pingPongRenderTarget = ap(t, e, n);
        let { _lodMax: r } = this;
        ({ sizeLods: this._sizeLods, lodPlanes: this._lodPlanes, sigmas: this._sigmas } = nv(r)), this._blurMaterial = iv(r, t, e);
      }
      return i;
    }
    _compileMaterial(t) {
      let e = new _e(this._lodPlanes[0], t);
      this._renderer.compile(e, Mu);
    }
    _sceneToCubeUV(t, e, n, i, r) {
      let l = new Me(90, 1, e, n), c = [1, -1, 1, 1, 1, 1], h = [1, 1, 1, -1, -1, -1], u = this._renderer, d = u.autoClear, f = u.toneMapping;
      u.getClearColor(sp), u.toneMapping = qn, u.autoClear = false;
      let m = new Tn({ name: "PMREM.Background", side: Ve, depthWrite: false, depthTest: false }), _ = new _e(new Ni, m), g = false, p = t.background;
      p ? p.isColor && (m.color.copy(p), t.background = null, g = true) : (m.color.copy(sp), g = true);
      for (let y = 0;y < 6; y++) {
        let v = y % 3;
        v === 0 ? (l.up.set(0, c[y], 0), l.position.set(r.x, r.y, r.z), l.lookAt(r.x + h[y], r.y, r.z)) : v === 1 ? (l.up.set(0, 0, c[y]), l.position.set(r.x, r.y, r.z), l.lookAt(r.x, r.y + h[y], r.z)) : (l.up.set(0, c[y], 0), l.position.set(r.x, r.y, r.z), l.lookAt(r.x, r.y, r.z + h[y]));
        let x = this._cubeSize;
        Yl(i, v * x, y > 2 ? x : 0, x, x), u.setRenderTarget(i), g && u.render(_, l), u.render(t, l);
      }
      _.geometry.dispose(), _.material.dispose(), u.toneMapping = f, u.autoClear = d, t.background = p;
    }
    _textureToCubeUV(t, e) {
      let n = this._renderer, i = t.mapping === Yn || t.mapping === ci;
      i ? (this._cubemapMaterial === null && (this._cubemapMaterial = lp()), this._cubemapMaterial.uniforms.flipEnvMap.value = t.isRenderTargetTexture === false ? -1 : 1) : this._equirectMaterial === null && (this._equirectMaterial = op());
      let r = i ? this._cubemapMaterial : this._equirectMaterial, a = new _e(this._lodPlanes[0], r), o = r.uniforms;
      o.envMap.value = t;
      let l = this._cubeSize;
      Yl(e, 0, 0, 3 * l, 2 * l), n.setRenderTarget(e), n.render(a, Mu);
    }
    _applyPMREM(t) {
      let e = this._renderer, n = e.autoClear;
      e.autoClear = false;
      let i = this._lodPlanes.length;
      for (let r = 1;r < i; r++) {
        let a = Math.sqrt(this._sigmas[r] * this._sigmas[r] - this._sigmas[r - 1] * this._sigmas[r - 1]), o = rp[(i - r - 1) % rp.length];
        this._blur(t, r - 1, r, a, o);
      }
      e.autoClear = n;
    }
    _blur(t, e, n, i, r) {
      let a = this._pingPongRenderTarget;
      this._halfBlur(t, a, e, n, i, "latitudinal", r), this._halfBlur(a, t, n, n, i, "longitudinal", r);
    }
    _halfBlur(t, e, n, i, r, a, o) {
      let l = this._renderer, c = this._blurMaterial;
      a !== "latitudinal" && a !== "longitudinal" && console.error("blur direction must be either latitudinal or longitudinal!");
      let h = 3, u = new _e(this._lodPlanes[i], c), d = c.uniforms, f = this._sizeLods[n] - 1, m = isFinite(r) ? Math.PI / (2 * f) : 2 * Math.PI / (2 * Ji - 1), _ = r / m, g = isFinite(r) ? 1 + Math.floor(h * _) : Ji;
      g > Ji && console.warn(`sigmaRadians, ${r}, is too large and will clip, as it requested ${g} samples when the maximum is set to ${Ji}`);
      let p = [], y = 0;
      for (let I = 0;I < Ji; ++I) {
        let P = I / _, b = Math.exp(-P * P / 2);
        p.push(b), I === 0 ? y += b : I < g && (y += 2 * b);
      }
      for (let I = 0;I < p.length; I++)
        p[I] = p[I] / y;
      d.envMap.value = t.texture, d.samples.value = g, d.weights.value = p, d.latitudinal.value = a === "latitudinal", o && (d.poleAxis.value = o);
      let { _lodMax: v } = this;
      d.dTheta.value = m, d.mipInt.value = v - n;
      let x = this._sizeLods[i], R = 3 * x * (i > v - Bs ? i - v + Bs : 0), T = 4 * (this._cubeSize - x);
      Yl(e, R, T, 3 * x, 2 * x), l.setRenderTarget(e), l.render(u, Mu);
    }
  };
  function nv(s34) {
    let t = [], e = [], n = [], i = s34, r = s34 - Bs + 1 + ip.length;
    for (let a = 0;a < r; a++) {
      let o = Math.pow(2, i);
      e.push(o);
      let l = 1 / o;
      a > s34 - Bs ? l = ip[a - s34 + Bs - 1] : a === 0 && (l = 0), n.push(l);
      let c = 1 / (o - 2), h = -c, u = 1 + c, d = [h, h, u, h, u, u, h, h, u, u, h, u], f = 6, m = 6, _ = 3, g = 2, p = 1, y = new Float32Array(_ * m * f), v = new Float32Array(g * m * f), x = new Float32Array(p * m * f);
      for (let T = 0;T < f; T++) {
        let I = T % 3 * 2 / 3 - 1, P = T > 2 ? 0 : -1, b = [I, P, 0, I + 2 / 3, P, 0, I + 2 / 3, P + 1, 0, I, P, 0, I + 2 / 3, P + 1, 0, I, P + 1, 0];
        y.set(b, _ * m * T), v.set(d, g * m * T);
        let M = [T, T, T, T, T, T];
        x.set(M, p * m * T);
      }
      let R = new qt;
      R.setAttribute("position", new ie(y, _)), R.setAttribute("uv", new ie(v, g)), R.setAttribute("faceIndex", new ie(x, p)), t.push(R), i > Bs && i--;
    }
    return { lodPlanes: t, sizeLods: e, sigmas: n };
  }
  function ap(s34, t, e) {
    let n = new hn(s34, t, e);
    return n.texture.mapping = Ps, n.texture.name = "PMREM.cubeUv", n.scissorTest = true, n;
  }
  function Yl(s34, t, e, n, i) {
    s34.viewport.set(t, e, n, i), s34.scissor.set(t, e, n, i);
  }
  function iv(s34, t, e) {
    let n = new Float32Array(Ji), i = new w(0, 1, 0);
    return new tn({ name: "SphericalGaussianBlur", defines: { n: Ji, CUBEUV_TEXEL_WIDTH: 1 / t, CUBEUV_TEXEL_HEIGHT: 1 / e, CUBEUV_MAX_MIP: `${s34}.0` }, uniforms: { envMap: { value: null }, samples: { value: 1 }, weights: { value: n }, latitudinal: { value: false }, dTheta: { value: 0 }, mipInt: { value: 0 }, poleAxis: { value: i } }, vertexShader: Nu(), fragmentShader: `

			precision mediump float;
			precision mediump int;

			varying vec3 vOutputDirection;

			uniform sampler2D envMap;
			uniform int samples;
			uniform float weights[ n ];
			uniform bool latitudinal;
			uniform float dTheta;
			uniform float mipInt;
			uniform vec3 poleAxis;

			#define ENVMAP_TYPE_CUBE_UV
			#include <cube_uv_reflection_fragment>

			vec3 getSample( float theta, vec3 axis ) {

				float cosTheta = cos( theta );
				// Rodrigues' axis-angle rotation
				vec3 sampleDirection = vOutputDirection * cosTheta
					+ cross( axis, vOutputDirection ) * sin( theta )
					+ axis * dot( axis, vOutputDirection ) * ( 1.0 - cosTheta );

				return bilinearCubeUV( envMap, sampleDirection, mipInt );

			}

			void main() {

				vec3 axis = latitudinal ? poleAxis : cross( poleAxis, vOutputDirection );

				if ( all( equal( axis, vec3( 0.0 ) ) ) ) {

					axis = vec3( vOutputDirection.z, 0.0, - vOutputDirection.x );

				}

				axis = normalize( axis );

				gl_FragColor = vec4( 0.0, 0.0, 0.0, 1.0 );
				gl_FragColor.rgb += weights[ 0 ] * getSample( 0.0, axis );

				for ( int i = 1; i < n; i++ ) {

					if ( i >= samples ) {

						break;

					}

					float theta = dTheta * float( i );
					gl_FragColor.rgb += weights[ i ] * getSample( -1.0 * theta, axis );
					gl_FragColor.rgb += weights[ i ] * getSample( theta, axis );

				}

			}
		`, blending: Xn, depthTest: false, depthWrite: false });
  }
  function op() {
    return new tn({ name: "EquirectangularToCubeUV", uniforms: { envMap: { value: null } }, vertexShader: Nu(), fragmentShader: `

			precision mediump float;
			precision mediump int;

			varying vec3 vOutputDirection;

			uniform sampler2D envMap;

			#include <common>

			void main() {

				vec3 outputDirection = normalize( vOutputDirection );
				vec2 uv = equirectUv( outputDirection );

				gl_FragColor = vec4( texture2D ( envMap, uv ).rgb, 1.0 );

			}
		`, blending: Xn, depthTest: false, depthWrite: false });
  }
  function lp() {
    return new tn({ name: "CubemapToCubeUV", uniforms: { envMap: { value: null }, flipEnvMap: { value: -1 } }, vertexShader: Nu(), fragmentShader: `

			precision mediump float;
			precision mediump int;

			uniform float flipEnvMap;

			varying vec3 vOutputDirection;

			uniform samplerCube envMap;

			void main() {

				gl_FragColor = textureCube( envMap, vec3( flipEnvMap * vOutputDirection.x, vOutputDirection.yz ) );

			}
		`, blending: Xn, depthTest: false, depthWrite: false });
  }
  function Nu() {
    return `

		precision mediump float;
		precision mediump int;

		attribute float faceIndex;

		varying vec3 vOutputDirection;

		// RH coordinate system; PMREM face-indexing convention
		vec3 getDirection( vec2 uv, float face ) {

			uv = 2.0 * uv - 1.0;

			vec3 direction = vec3( uv, 1.0 );

			if ( face == 0.0 ) {

				direction = direction.zyx; // ( 1, v, u ) pos x

			} else if ( face == 1.0 ) {

				direction = direction.xzy;
				direction.xz *= -1.0; // ( -u, 1, -v ) pos y

			} else if ( face == 2.0 ) {

				direction.x *= -1.0; // ( -u, v, 1 ) pos z

			} else if ( face == 3.0 ) {

				direction = direction.zyx;
				direction.xz *= -1.0; // ( -1, v, -u ) neg x

			} else if ( face == 4.0 ) {

				direction = direction.xzy;
				direction.xy *= -1.0; // ( -u, -1, v ) neg y

			} else if ( face == 5.0 ) {

				direction.z *= -1.0; // ( u, v, -1 ) neg z

			}

			return direction;

		}

		void main() {

			vOutputDirection = getDirection( uv, faceIndex );
			gl_Position = vec4( position, 1.0 );

		}
	`;
  }
  function sv(s34) {
    let t = new WeakMap, e = null;
    function n(o) {
      if (o && o.isTexture) {
        let l = o.mapping, c = l === Vr || l === Hr, h = l === Yn || l === ci;
        if (c || h) {
          let u = t.get(o), d = u !== undefined ? u.texture.pmremVersion : 0;
          if (o.isRenderTargetTexture && o.pmremVersion !== d)
            return e === null && (e = new Jl(s34)), u = c ? e.fromEquirectangular(o, u) : e.fromCubemap(o, u), u.texture.pmremVersion = o.pmremVersion, t.set(o, u), u.texture;
          if (u !== undefined)
            return u.texture;
          {
            let f = o.image;
            return c && f && f.height > 0 || h && f && i(f) ? (e === null && (e = new Jl(s34)), u = c ? e.fromEquirectangular(o) : e.fromCubemap(o), u.texture.pmremVersion = o.pmremVersion, t.set(o, u), o.addEventListener("dispose", r), u.texture) : null;
          }
        }
      }
      return o;
    }
    function i(o) {
      let l = 0, c = 6;
      for (let h = 0;h < c; h++)
        o[h] !== undefined && l++;
      return l === c;
    }
    function r(o) {
      let l = o.target;
      l.removeEventListener("dispose", r);
      let c = t.get(l);
      c !== undefined && (t.delete(l), c.dispose());
    }
    function a() {
      t = new WeakMap, e !== null && (e.dispose(), e = null);
    }
    return { get: n, dispose: a };
  }
  function rv(s34) {
    let t = {};
    function e(n) {
      if (t[n] !== undefined)
        return t[n];
      let i;
      switch (n) {
        case "WEBGL_depth_texture":
          i = s34.getExtension("WEBGL_depth_texture") || s34.getExtension("MOZ_WEBGL_depth_texture") || s34.getExtension("WEBKIT_WEBGL_depth_texture");
          break;
        case "EXT_texture_filter_anisotropic":
          i = s34.getExtension("EXT_texture_filter_anisotropic") || s34.getExtension("MOZ_EXT_texture_filter_anisotropic") || s34.getExtension("WEBKIT_EXT_texture_filter_anisotropic");
          break;
        case "WEBGL_compressed_texture_s3tc":
          i = s34.getExtension("WEBGL_compressed_texture_s3tc") || s34.getExtension("MOZ_WEBGL_compressed_texture_s3tc") || s34.getExtension("WEBKIT_WEBGL_compressed_texture_s3tc");
          break;
        case "WEBGL_compressed_texture_pvrtc":
          i = s34.getExtension("WEBGL_compressed_texture_pvrtc") || s34.getExtension("WEBKIT_WEBGL_compressed_texture_pvrtc");
          break;
        default:
          i = s34.getExtension(n);
      }
      return t[n] = i, i;
    }
    return { has: function(n) {
      return e(n) !== null;
    }, init: function() {
      e("EXT_color_buffer_float"), e("WEBGL_clip_cull_distance"), e("OES_texture_float_linear"), e("EXT_color_buffer_half_float"), e("WEBGL_multisampled_render_to_texture"), e("WEBGL_render_shared_exponent");
    }, get: function(n) {
      let i = e(n);
      return i === null && Ui("THREE.WebGLRenderer: " + n + " extension not supported."), i;
    } };
  }
  function av(s34, t, e, n) {
    let i = {}, r = new WeakMap;
    function a(u) {
      let d = u.target;
      d.index !== null && t.remove(d.index);
      for (let m in d.attributes)
        t.remove(d.attributes[m]);
      d.removeEventListener("dispose", a), delete i[d.id];
      let f = r.get(d);
      f && (t.remove(f), r.delete(d)), n.releaseStatesOfGeometry(d), d.isInstancedBufferGeometry === true && delete d._maxInstanceCount, e.memory.geometries--;
    }
    function o(u, d) {
      return i[d.id] === true || (d.addEventListener("dispose", a), i[d.id] = true, e.memory.geometries++), d;
    }
    function l(u) {
      let d = u.attributes;
      for (let f in d)
        t.update(d[f], s34.ARRAY_BUFFER);
    }
    function c(u) {
      let d = [], f = u.index, m = u.attributes.position, _ = 0;
      if (f !== null) {
        let y = f.array;
        _ = f.version;
        for (let v = 0, x = y.length;v < x; v += 3) {
          let R = y[v + 0], T = y[v + 1], I = y[v + 2];
          d.push(R, T, T, I, I, R);
        }
      } else if (m !== undefined) {
        let y = m.array;
        _ = m.version;
        for (let v = 0, x = y.length / 3 - 1;v < x; v += 3) {
          let R = v + 0, T = v + 1, I = v + 2;
          d.push(R, T, T, I, I, R);
        }
      } else
        return;
      let g = new ((mu(d)) ? pr : fr)(d, 1);
      g.version = _;
      let p = r.get(u);
      p && t.remove(p), r.set(u, g);
    }
    function h(u) {
      let d = r.get(u);
      if (d) {
        let f = u.index;
        f !== null && d.version < f.version && c(u);
      } else
        c(u);
      return r.get(u);
    }
    return { get: o, update: l, getWireframeAttribute: h };
  }
  function ov(s34, t, e) {
    let n;
    function i(d) {
      n = d;
    }
    let r, a;
    function o(d) {
      r = d.type, a = d.bytesPerElement;
    }
    function l(d, f) {
      s34.drawElements(n, f, r, d * a), e.update(f, n, 1);
    }
    function c(d, f, m) {
      m !== 0 && (s34.drawElementsInstanced(n, f, r, d * a, m), e.update(f, n, m));
    }
    function h(d, f, m) {
      if (m === 0)
        return;
      t.get("WEBGL_multi_draw").multiDrawElementsWEBGL(n, f, 0, r, d, 0, m);
      let g = 0;
      for (let p = 0;p < m; p++)
        g += f[p];
      e.update(g, n, 1);
    }
    function u(d, f, m, _) {
      if (m === 0)
        return;
      let g = t.get("WEBGL_multi_draw");
      if (g === null)
        for (let p = 0;p < d.length; p++)
          c(d[p] / a, f[p], _[p]);
      else {
        g.multiDrawElementsInstancedWEBGL(n, f, 0, r, d, 0, _, 0, m);
        let p = 0;
        for (let y = 0;y < m; y++)
          p += f[y] * _[y];
        e.update(p, n, 1);
      }
    }
    this.setMode = i, this.setIndex = o, this.render = l, this.renderInstances = c, this.renderMultiDraw = h, this.renderMultiDrawInstances = u;
  }
  function lv(s34) {
    let t = { geometries: 0, textures: 0 }, e = { frame: 0, calls: 0, triangles: 0, points: 0, lines: 0 };
    function n(r, a, o) {
      switch (e.calls++, a) {
        case s34.TRIANGLES:
          e.triangles += o * (r / 3);
          break;
        case s34.LINES:
          e.lines += o * (r / 2);
          break;
        case s34.LINE_STRIP:
          e.lines += o * (r - 1);
          break;
        case s34.LINE_LOOP:
          e.lines += o * r;
          break;
        case s34.POINTS:
          e.points += o * r;
          break;
        default:
          console.error("THREE.WebGLInfo: Unknown draw mode:", a);
          break;
      }
    }
    function i() {
      e.calls = 0, e.triangles = 0, e.points = 0, e.lines = 0;
    }
    return { memory: t, render: e, programs: null, autoReset: true, reset: i, update: n };
  }
  function cv(s34, t, e) {
    let n = new WeakMap, i = new te;
    function r(a, o, l) {
      let c = a.morphTargetInfluences, h = o.morphAttributes.position || o.morphAttributes.normal || o.morphAttributes.color, u = h !== undefined ? h.length : 0, d = n.get(o);
      if (d === undefined || d.count !== u) {
        let b = function() {
          I.dispose(), n.delete(o), o.removeEventListener("dispose", b);
        };
        d !== undefined && d.texture.dispose();
        let f = o.morphAttributes.position !== undefined, m = o.morphAttributes.normal !== undefined, _ = o.morphAttributes.color !== undefined, g = o.morphAttributes.position || [], p = o.morphAttributes.normal || [], y = o.morphAttributes.color || [], v = 0;
        f === true && (v = 1), m === true && (v = 2), _ === true && (v = 3);
        let x = o.attributes.position.count * v, R = 1;
        x > t.maxTextureSize && (R = Math.ceil(x / t.maxTextureSize), x = t.maxTextureSize);
        let T = new Float32Array(x * R * 4 * u), I = new vs(T, x, R, u);
        I.type = qe, I.needsUpdate = true;
        let P = v * 4;
        for (let M = 0;M < u; M++) {
          let L = g[M], B = p[M], O = y[M], V = x * R * 4 * M;
          for (let Z = 0;Z < L.count; Z++) {
            let H = Z * P;
            f === true && (i.fromBufferAttribute(L, Z), T[V + H + 0] = i.x, T[V + H + 1] = i.y, T[V + H + 2] = i.z, T[V + H + 3] = 0), m === true && (i.fromBufferAttribute(B, Z), T[V + H + 4] = i.x, T[V + H + 5] = i.y, T[V + H + 6] = i.z, T[V + H + 7] = 0), _ === true && (i.fromBufferAttribute(O, Z), T[V + H + 8] = i.x, T[V + H + 9] = i.y, T[V + H + 10] = i.z, T[V + H + 11] = O.itemSize === 4 ? i.w : 1);
          }
        }
        d = { count: u, texture: I, size: new $(x, R) }, n.set(o, d), o.addEventListener("dispose", b);
      }
      if (a.isInstancedMesh === true && a.morphTexture !== null)
        l.getUniforms().setValue(s34, "morphTexture", a.morphTexture, e);
      else {
        let f = 0;
        for (let _ = 0;_ < c.length; _++)
          f += c[_];
        let m = o.morphTargetsRelative ? 1 : 1 - f;
        l.getUniforms().setValue(s34, "morphTargetBaseInfluence", m), l.getUniforms().setValue(s34, "morphTargetInfluences", c);
      }
      l.getUniforms().setValue(s34, "morphTargetsTexture", d.texture, e), l.getUniforms().setValue(s34, "morphTargetsTextureSize", d.size);
    }
    return { update: r };
  }
  function hv(s34, t, e, n) {
    let i = new WeakMap;
    function r(l) {
      let c = n.render.frame, h = l.geometry, u = t.get(l, h);
      if (i.get(u) !== c && (t.update(u), i.set(u, c)), l.isInstancedMesh && (l.hasEventListener("dispose", o) === false && l.addEventListener("dispose", o), i.get(l) !== c && (e.update(l.instanceMatrix, s34.ARRAY_BUFFER), l.instanceColor !== null && e.update(l.instanceColor, s34.ARRAY_BUFFER), i.set(l, c))), l.isSkinnedMesh) {
        let d = l.skeleton;
        i.get(d) !== c && (d.update(), i.set(d, c));
      }
      return u;
    }
    function a() {
      i = new WeakMap;
    }
    function o(l) {
      let c = l.target;
      c.removeEventListener("dispose", o), e.remove(c.instanceMatrix), c.instanceColor !== null && e.remove(c.instanceColor);
    }
    return { update: r, dispose: a };
  }
  var Cp = new ye;
  var cp = new xr(1, 1);
  var Rp = new vs;
  var Ip = new ys;
  var Pp = new Fi;
  var hp = [];
  var up = [];
  var dp = new Float32Array(16);
  var fp = new Float32Array(9);
  var pp = new Float32Array(4);
  function ks(s34, t, e) {
    let n = s34[0];
    if (n <= 0 || n > 0)
      return s34;
    let i = t * e, r = hp[i];
    if (r === undefined && (r = new Float32Array(i), hp[i] = r), t !== 0) {
      n.toArray(r, 0);
      for (let a = 1, o = 0;a !== t; ++a)
        o += e, s34[a].toArray(r, o);
    }
    return r;
  }
  function Ee(s34, t) {
    if (s34.length !== t.length)
      return false;
    for (let e = 0, n = s34.length;e < n; e++)
      if (s34[e] !== t[e])
        return false;
    return true;
  }
  function Te(s34, t) {
    for (let e = 0, n = t.length;e < n; e++)
      s34[e] = t[e];
  }
  function $l(s34, t) {
    let e = up[t];
    e === undefined && (e = new Int32Array(t), up[t] = e);
    for (let n = 0;n !== t; ++n)
      e[n] = s34.allocateTextureUnit();
    return e;
  }
  function uv(s34, t) {
    let e = this.cache;
    e[0] !== t && (s34.uniform1f(this.addr, t), e[0] = t);
  }
  function dv(s34, t) {
    let e = this.cache;
    if (t.x !== undefined)
      (e[0] !== t.x || e[1] !== t.y) && (s34.uniform2f(this.addr, t.x, t.y), e[0] = t.x, e[1] = t.y);
    else {
      if (Ee(e, t))
        return;
      s34.uniform2fv(this.addr, t), Te(e, t);
    }
  }
  function fv(s34, t) {
    let e = this.cache;
    if (t.x !== undefined)
      (e[0] !== t.x || e[1] !== t.y || e[2] !== t.z) && (s34.uniform3f(this.addr, t.x, t.y, t.z), e[0] = t.x, e[1] = t.y, e[2] = t.z);
    else if (t.r !== undefined)
      (e[0] !== t.r || e[1] !== t.g || e[2] !== t.b) && (s34.uniform3f(this.addr, t.r, t.g, t.b), e[0] = t.r, e[1] = t.g, e[2] = t.b);
    else {
      if (Ee(e, t))
        return;
      s34.uniform3fv(this.addr, t), Te(e, t);
    }
  }
  function pv(s34, t) {
    let e = this.cache;
    if (t.x !== undefined)
      (e[0] !== t.x || e[1] !== t.y || e[2] !== t.z || e[3] !== t.w) && (s34.uniform4f(this.addr, t.x, t.y, t.z, t.w), e[0] = t.x, e[1] = t.y, e[2] = t.z, e[3] = t.w);
    else {
      if (Ee(e, t))
        return;
      s34.uniform4fv(this.addr, t), Te(e, t);
    }
  }
  function mv(s34, t) {
    let e = this.cache, n = t.elements;
    if (n === undefined) {
      if (Ee(e, t))
        return;
      s34.uniformMatrix2fv(this.addr, false, t), Te(e, t);
    } else {
      if (Ee(e, n))
        return;
      pp.set(n), s34.uniformMatrix2fv(this.addr, false, pp), Te(e, n);
    }
  }
  function gv(s34, t) {
    let e = this.cache, n = t.elements;
    if (n === undefined) {
      if (Ee(e, t))
        return;
      s34.uniformMatrix3fv(this.addr, false, t), Te(e, t);
    } else {
      if (Ee(e, n))
        return;
      fp.set(n), s34.uniformMatrix3fv(this.addr, false, fp), Te(e, n);
    }
  }
  function _v(s34, t) {
    let e = this.cache, n = t.elements;
    if (n === undefined) {
      if (Ee(e, t))
        return;
      s34.uniformMatrix4fv(this.addr, false, t), Te(e, t);
    } else {
      if (Ee(e, n))
        return;
      dp.set(n), s34.uniformMatrix4fv(this.addr, false, dp), Te(e, n);
    }
  }
  function xv(s34, t) {
    let e = this.cache;
    e[0] !== t && (s34.uniform1i(this.addr, t), e[0] = t);
  }
  function vv(s34, t) {
    let e = this.cache;
    if (t.x !== undefined)
      (e[0] !== t.x || e[1] !== t.y) && (s34.uniform2i(this.addr, t.x, t.y), e[0] = t.x, e[1] = t.y);
    else {
      if (Ee(e, t))
        return;
      s34.uniform2iv(this.addr, t), Te(e, t);
    }
  }
  function yv(s34, t) {
    let e = this.cache;
    if (t.x !== undefined)
      (e[0] !== t.x || e[1] !== t.y || e[2] !== t.z) && (s34.uniform3i(this.addr, t.x, t.y, t.z), e[0] = t.x, e[1] = t.y, e[2] = t.z);
    else {
      if (Ee(e, t))
        return;
      s34.uniform3iv(this.addr, t), Te(e, t);
    }
  }
  function Mv(s34, t) {
    let e = this.cache;
    if (t.x !== undefined)
      (e[0] !== t.x || e[1] !== t.y || e[2] !== t.z || e[3] !== t.w) && (s34.uniform4i(this.addr, t.x, t.y, t.z, t.w), e[0] = t.x, e[1] = t.y, e[2] = t.z, e[3] = t.w);
    else {
      if (Ee(e, t))
        return;
      s34.uniform4iv(this.addr, t), Te(e, t);
    }
  }
  function Sv(s34, t) {
    let e = this.cache;
    e[0] !== t && (s34.uniform1ui(this.addr, t), e[0] = t);
  }
  function bv(s34, t) {
    let e = this.cache;
    if (t.x !== undefined)
      (e[0] !== t.x || e[1] !== t.y) && (s34.uniform2ui(this.addr, t.x, t.y), e[0] = t.x, e[1] = t.y);
    else {
      if (Ee(e, t))
        return;
      s34.uniform2uiv(this.addr, t), Te(e, t);
    }
  }
  function Ev(s34, t) {
    let e = this.cache;
    if (t.x !== undefined)
      (e[0] !== t.x || e[1] !== t.y || e[2] !== t.z) && (s34.uniform3ui(this.addr, t.x, t.y, t.z), e[0] = t.x, e[1] = t.y, e[2] = t.z);
    else {
      if (Ee(e, t))
        return;
      s34.uniform3uiv(this.addr, t), Te(e, t);
    }
  }
  function Tv(s34, t) {
    let e = this.cache;
    if (t.x !== undefined)
      (e[0] !== t.x || e[1] !== t.y || e[2] !== t.z || e[3] !== t.w) && (s34.uniform4ui(this.addr, t.x, t.y, t.z, t.w), e[0] = t.x, e[1] = t.y, e[2] = t.z, e[3] = t.w);
    else {
      if (Ee(e, t))
        return;
      s34.uniform4uiv(this.addr, t), Te(e, t);
    }
  }
  function Av(s34, t, e) {
    let n = this.cache, i = e.allocateTextureUnit();
    n[0] !== i && (s34.uniform1i(this.addr, i), n[0] = i);
    let r;
    this.type === s34.SAMPLER_2D_SHADOW ? (cp.compareFunction = du, r = cp) : r = Cp, e.setTexture2D(t || r, i);
  }
  function wv(s34, t, e) {
    let n = this.cache, i = e.allocateTextureUnit();
    n[0] !== i && (s34.uniform1i(this.addr, i), n[0] = i), e.setTexture3D(t || Ip, i);
  }
  function Cv(s34, t, e) {
    let n = this.cache, i = e.allocateTextureUnit();
    n[0] !== i && (s34.uniform1i(this.addr, i), n[0] = i), e.setTextureCube(t || Pp, i);
  }
  function Rv(s34, t, e) {
    let n = this.cache, i = e.allocateTextureUnit();
    n[0] !== i && (s34.uniform1i(this.addr, i), n[0] = i), e.setTexture2DArray(t || Rp, i);
  }
  function Iv(s34) {
    switch (s34) {
      case 5126:
        return uv;
      case 35664:
        return dv;
      case 35665:
        return fv;
      case 35666:
        return pv;
      case 35674:
        return mv;
      case 35675:
        return gv;
      case 35676:
        return _v;
      case 5124:
      case 35670:
        return xv;
      case 35667:
      case 35671:
        return vv;
      case 35668:
      case 35672:
        return yv;
      case 35669:
      case 35673:
        return Mv;
      case 5125:
        return Sv;
      case 36294:
        return bv;
      case 36295:
        return Ev;
      case 36296:
        return Tv;
      case 35678:
      case 36198:
      case 36298:
      case 36306:
      case 35682:
        return Av;
      case 35679:
      case 36299:
      case 36307:
        return wv;
      case 35680:
      case 36300:
      case 36308:
      case 36293:
        return Cv;
      case 36289:
      case 36303:
      case 36311:
      case 36292:
        return Rv;
    }
  }
  function Pv(s34, t) {
    s34.uniform1fv(this.addr, t);
  }
  function Lv(s34, t) {
    let e = ks(t, this.size, 2);
    s34.uniform2fv(this.addr, e);
  }
  function Dv(s34, t) {
    let e = ks(t, this.size, 3);
    s34.uniform3fv(this.addr, e);
  }
  function Uv(s34, t) {
    let e = ks(t, this.size, 4);
    s34.uniform4fv(this.addr, e);
  }
  function Nv(s34, t) {
    let e = ks(t, this.size, 4);
    s34.uniformMatrix2fv(this.addr, false, e);
  }
  function Fv(s34, t) {
    let e = ks(t, this.size, 9);
    s34.uniformMatrix3fv(this.addr, false, e);
  }
  function Ov(s34, t) {
    let e = ks(t, this.size, 16);
    s34.uniformMatrix4fv(this.addr, false, e);
  }
  function Bv(s34, t) {
    s34.uniform1iv(this.addr, t);
  }
  function zv(s34, t) {
    s34.uniform2iv(this.addr, t);
  }
  function kv(s34, t) {
    s34.uniform3iv(this.addr, t);
  }
  function Vv(s34, t) {
    s34.uniform4iv(this.addr, t);
  }
  function Hv(s34, t) {
    s34.uniform1uiv(this.addr, t);
  }
  function Gv(s34, t) {
    s34.uniform2uiv(this.addr, t);
  }
  function Wv(s34, t) {
    s34.uniform3uiv(this.addr, t);
  }
  function Xv(s34, t) {
    s34.uniform4uiv(this.addr, t);
  }
  function qv(s34, t, e) {
    let n = this.cache, i = t.length, r = $l(e, i);
    Ee(n, r) || (s34.uniform1iv(this.addr, r), Te(n, r));
    for (let a = 0;a !== i; ++a)
      e.setTexture2D(t[a] || Cp, r[a]);
  }
  function Yv(s34, t, e) {
    let n = this.cache, i = t.length, r = $l(e, i);
    Ee(n, r) || (s34.uniform1iv(this.addr, r), Te(n, r));
    for (let a = 0;a !== i; ++a)
      e.setTexture3D(t[a] || Ip, r[a]);
  }
  function Zv(s34, t, e) {
    let n = this.cache, i = t.length, r = $l(e, i);
    Ee(n, r) || (s34.uniform1iv(this.addr, r), Te(n, r));
    for (let a = 0;a !== i; ++a)
      e.setTextureCube(t[a] || Pp, r[a]);
  }
  function Jv(s34, t, e) {
    let n = this.cache, i = t.length, r = $l(e, i);
    Ee(n, r) || (s34.uniform1iv(this.addr, r), Te(n, r));
    for (let a = 0;a !== i; ++a)
      e.setTexture2DArray(t[a] || Rp, r[a]);
  }
  function $v(s34) {
    switch (s34) {
      case 5126:
        return Pv;
      case 35664:
        return Lv;
      case 35665:
        return Dv;
      case 35666:
        return Uv;
      case 35674:
        return Nv;
      case 35675:
        return Fv;
      case 35676:
        return Ov;
      case 5124:
      case 35670:
        return Bv;
      case 35667:
      case 35671:
        return zv;
      case 35668:
      case 35672:
        return kv;
      case 35669:
      case 35673:
        return Vv;
      case 5125:
        return Hv;
      case 36294:
        return Gv;
      case 36295:
        return Wv;
      case 36296:
        return Xv;
      case 35678:
      case 36198:
      case 36298:
      case 36306:
      case 35682:
        return qv;
      case 35679:
      case 36299:
      case 36307:
        return Yv;
      case 35680:
      case 36300:
      case 36308:
      case 36293:
        return Zv;
      case 36289:
      case 36303:
      case 36311:
      case 36292:
        return Jv;
    }
  }
  var wu = class {
    constructor(t, e, n) {
      this.id = t, this.addr = n, this.cache = [], this.type = e.type, this.setValue = Iv(e.type);
    }
  };
  var Cu = class {
    constructor(t, e, n) {
      this.id = t, this.addr = n, this.cache = [], this.type = e.type, this.size = e.size, this.setValue = $v(e.type);
    }
  };
  var Ru = class {
    constructor(t) {
      this.id = t, this.seq = [], this.map = {};
    }
    setValue(t, e, n) {
      let i = this.seq;
      for (let r = 0, a = i.length;r !== a; ++r) {
        let o = i[r];
        o.setValue(t, e[o.id], n);
      }
    }
  };
  var Au = /(\w+)(\])?(\[|\.)?/g;
  function mp(s34, t) {
    s34.seq.push(t), s34.map[t.id] = t;
  }
  function Kv(s34, t, e) {
    let n = s34.name, i = n.length;
    for (Au.lastIndex = 0;; ) {
      let r = Au.exec(n), a = Au.lastIndex, o = r[1], l = r[2] === "]", c = r[3];
      if (l && (o = o | 0), c === undefined || c === "[" && a + 2 === i) {
        mp(e, c === undefined ? new wu(o, s34, t) : new Cu(o, s34, t));
        break;
      } else {
        let u = e.map[o];
        u === undefined && (u = new Ru(o), mp(e, u)), e = u;
      }
    }
  }
  var zs = class {
    constructor(t, e) {
      this.seq = [], this.map = {};
      let n = t.getProgramParameter(e, t.ACTIVE_UNIFORMS);
      for (let i = 0;i < n; ++i) {
        let r = t.getActiveUniform(e, i), a = t.getUniformLocation(e, r.name);
        Kv(r, a, this);
      }
    }
    setValue(t, e, n, i) {
      let r = this.map[e];
      r !== undefined && r.setValue(t, n, i);
    }
    setOptional(t, e, n) {
      let i = e[n];
      i !== undefined && this.setValue(t, n, i);
    }
    static upload(t, e, n, i) {
      for (let r = 0, a = e.length;r !== a; ++r) {
        let o = e[r], l = n[o.id];
        l.needsUpdate !== false && o.setValue(t, l.value, i);
      }
    }
    static seqWithValue(t, e) {
      let n = [];
      for (let i = 0, r = t.length;i !== r; ++i) {
        let a = t[i];
        a.id in e && n.push(a);
      }
      return n;
    }
  };
  function gp(s34, t, e) {
    let n = s34.createShader(t);
    return s34.shaderSource(n, e), s34.compileShader(n), n;
  }
  var Qv = 37297;
  var jv = 0;
  function ty(s34, t) {
    let e = s34.split(`
`), n = [], i = Math.max(t - 6, 0), r = Math.min(t + 6, e.length);
    for (let a = i;a < r; a++) {
      let o = a + 1;
      n.push(`${o === t ? ">" : " "} ${o}: ${e[a]}`);
    }
    return n.join(`
`);
  }
  var _p = new Gt;
  function ey(s34) {
    Qt._getMatrix(_p, Qt.workingColorSpace, s34);
    let t = `mat3( ${_p.elements.map((e) => e.toFixed(4))} )`;
    switch (Qt.getTransfer(s34)) {
      case cr:
        return [t, "LinearTransferOETF"];
      case ae:
        return [t, "sRGBTransferOETF"];
      default:
        return console.warn("THREE.WebGLProgram: Unsupported color space: ", s34), [t, "LinearTransferOETF"];
    }
  }
  function xp(s34, t, e) {
    let n = s34.getShaderParameter(t, s34.COMPILE_STATUS), i = s34.getShaderInfoLog(t).trim();
    if (n && i === "")
      return "";
    let r = /ERROR: 0:(\d+)/.exec(i);
    if (r) {
      let a = parseInt(r[1]);
      return e.toUpperCase() + `

` + i + `

` + ty(s34.getShaderSource(t), a);
    } else
      return i;
  }
  function ny(s34, t) {
    let e = ey(t);
    return [`vec4 ${s34}( vec4 value ) {`, `	return ${e[1]}( vec4( value.rgb * ${e[0]}, value.a ) );`, "}"].join(`
`);
  }
  function iy(s34, t) {
    let e;
    switch (t) {
      case Mf:
        e = "Linear";
        break;
      case Sf:
        e = "Reinhard";
        break;
      case bf:
        e = "Cineon";
        break;
      case Ef:
        e = "ACESFilmic";
        break;
      case Af:
        e = "AgX";
        break;
      case wf:
        e = "Neutral";
        break;
      case Tf:
        e = "Custom";
        break;
      default:
        console.warn("THREE.WebGLProgram: Unsupported toneMapping:", t), e = "Linear";
    }
    return "vec3 " + s34 + "( vec3 color ) { return " + e + "ToneMapping( color ); }";
  }
  var Zl = new w;
  function sy() {
    Qt.getLuminanceCoefficients(Zl);
    let s34 = Zl.x.toFixed(4), t = Zl.y.toFixed(4), e = Zl.z.toFixed(4);
    return ["float luminance( const in vec3 rgb ) {", `	const vec3 weights = vec3( ${s34}, ${t}, ${e} );`, "\treturn dot( weights, rgb );", "}"].join(`
`);
  }
  function ry(s34) {
    return [s34.extensionClipCullDistance ? "#extension GL_ANGLE_clip_cull_distance : require" : "", s34.extensionMultiDraw ? "#extension GL_ANGLE_multi_draw : require" : ""].filter($r).join(`
`);
  }
  function ay(s34) {
    let t = [];
    for (let e in s34) {
      let n = s34[e];
      n !== false && t.push("#define " + e + " " + n);
    }
    return t.join(`
`);
  }
  function oy(s34, t) {
    let e = {}, n = s34.getProgramParameter(t, s34.ACTIVE_ATTRIBUTES);
    for (let i = 0;i < n; i++) {
      let r = s34.getActiveAttrib(t, i), a = r.name, o = 1;
      r.type === s34.FLOAT_MAT2 && (o = 2), r.type === s34.FLOAT_MAT3 && (o = 3), r.type === s34.FLOAT_MAT4 && (o = 4), e[a] = { type: r.type, location: s34.getAttribLocation(t, a), locationSize: o };
    }
    return e;
  }
  function $r(s34) {
    return s34 !== "";
  }
  function vp(s34, t) {
    let e = t.numSpotLightShadows + t.numSpotLightMaps - t.numSpotLightShadowsWithMaps;
    return s34.replace(/NUM_DIR_LIGHTS/g, t.numDirLights).replace(/NUM_SPOT_LIGHTS/g, t.numSpotLights).replace(/NUM_SPOT_LIGHT_MAPS/g, t.numSpotLightMaps).replace(/NUM_SPOT_LIGHT_COORDS/g, e).replace(/NUM_RECT_AREA_LIGHTS/g, t.numRectAreaLights).replace(/NUM_POINT_LIGHTS/g, t.numPointLights).replace(/NUM_HEMI_LIGHTS/g, t.numHemiLights).replace(/NUM_DIR_LIGHT_SHADOWS/g, t.numDirLightShadows).replace(/NUM_SPOT_LIGHT_SHADOWS_WITH_MAPS/g, t.numSpotLightShadowsWithMaps).replace(/NUM_SPOT_LIGHT_SHADOWS/g, t.numSpotLightShadows).replace(/NUM_POINT_LIGHT_SHADOWS/g, t.numPointLightShadows);
  }
  function yp(s34, t) {
    return s34.replace(/NUM_CLIPPING_PLANES/g, t.numClippingPlanes).replace(/UNION_CLIPPING_PLANES/g, t.numClippingPlanes - t.numClipIntersection);
  }
  var ly = /^[ \t]*#include +<([\w\d./]+)>/gm;
  function Iu(s34) {
    return s34.replace(ly, hy);
  }
  var cy = new Map;
  function hy(s34, t) {
    let e = Jt[t];
    if (e === undefined) {
      let n = cy.get(t);
      if (n !== undefined)
        e = Jt[n], console.warn('THREE.WebGLRenderer: Shader chunk "%s" has been deprecated. Use "%s" instead.', t, n);
      else
        throw new Error("Can not resolve #include <" + t + ">");
    }
    return Iu(e);
  }
  var uy = /#pragma unroll_loop_start\s+for\s*\(\s*int\s+i\s*=\s*(\d+)\s*;\s*i\s*<\s*(\d+)\s*;\s*i\s*\+\+\s*\)\s*{([\s\S]+?)}\s+#pragma unroll_loop_end/g;
  function Mp(s34) {
    return s34.replace(uy, dy);
  }
  function dy(s34, t, e, n) {
    let i = "";
    for (let r = parseInt(t);r < parseInt(e); r++)
      i += n.replace(/\[\s*i\s*\]/g, "[ " + r + " ]").replace(/UNROLLED_LOOP_INDEX/g, r);
    return i;
  }
  function Sp(s34) {
    let t = `precision ${s34.precision} float;
	precision ${s34.precision} int;
	precision ${s34.precision} sampler2D;
	precision ${s34.precision} samplerCube;
	precision ${s34.precision} sampler3D;
	precision ${s34.precision} sampler2DArray;
	precision ${s34.precision} sampler2DShadow;
	precision ${s34.precision} samplerCubeShadow;
	precision ${s34.precision} sampler2DArrayShadow;
	precision ${s34.precision} isampler2D;
	precision ${s34.precision} isampler3D;
	precision ${s34.precision} isamplerCube;
	precision ${s34.precision} isampler2DArray;
	precision ${s34.precision} usampler2D;
	precision ${s34.precision} usampler3D;
	precision ${s34.precision} usamplerCube;
	precision ${s34.precision} usampler2DArray;
	`;
    return s34.precision === "highp" ? t += `
#define HIGH_PRECISION` : s34.precision === "mediump" ? t += `
#define MEDIUM_PRECISION` : s34.precision === "lowp" && (t += `
#define LOW_PRECISION`), t;
  }
  function fy(s34) {
    let t = "SHADOWMAP_TYPE_BASIC";
    return s34.shadowMapType === jh ? t = "SHADOWMAP_TYPE_PCF" : s34.shadowMapType === jd ? t = "SHADOWMAP_TYPE_PCF_SOFT" : s34.shadowMapType === Cn && (t = "SHADOWMAP_TYPE_VSM"), t;
  }
  function py(s34) {
    let t = "ENVMAP_TYPE_CUBE";
    if (s34.envMap)
      switch (s34.envMapMode) {
        case Yn:
        case ci:
          t = "ENVMAP_TYPE_CUBE";
          break;
        case Ps:
          t = "ENVMAP_TYPE_CUBE_UV";
          break;
      }
    return t;
  }
  function my(s34) {
    let t = "ENVMAP_MODE_REFLECTION";
    return s34.envMap && s34.envMapMode === ci && (t = "ENVMAP_MODE_REFRACTION"), t;
  }
  function gy(s34) {
    let t = "ENVMAP_BLENDING_NONE";
    if (s34.envMap)
      switch (s34.combine) {
        case kr:
          t = "ENVMAP_BLENDING_MULTIPLY";
          break;
        case vf:
          t = "ENVMAP_BLENDING_MIX";
          break;
        case yf:
          t = "ENVMAP_BLENDING_ADD";
          break;
      }
    return t;
  }
  function _y(s34) {
    let t = s34.envMapCubeUVHeight;
    if (t === null)
      return null;
    let e = Math.log2(t) - 2, n = 1 / t;
    return { texelWidth: 1 / (3 * Math.max(Math.pow(2, e), 112)), texelHeight: n, maxMip: e };
  }
  function xy(s34, t, e, n) {
    let i = s34.getContext(), r = e.defines, a = e.vertexShader, o = e.fragmentShader, l = fy(e), c = py(e), h = my(e), u = gy(e), d = _y(e), f = ry(e), m = ay(r), _ = i.createProgram(), g, p, y = e.glslVersion ? "#version " + e.glslVersion + `
` : "";
    e.isRawShaderMaterial ? (g = ["#define SHADER_TYPE " + e.shaderType, "#define SHADER_NAME " + e.shaderName, m].filter($r).join(`
`), g.length > 0 && (g += `
`), p = ["#define SHADER_TYPE " + e.shaderType, "#define SHADER_NAME " + e.shaderName, m].filter($r).join(`
`), p.length > 0 && (p += `
`)) : (g = [Sp(e), "#define SHADER_TYPE " + e.shaderType, "#define SHADER_NAME " + e.shaderName, m, e.extensionClipCullDistance ? "#define USE_CLIP_DISTANCE" : "", e.batching ? "#define USE_BATCHING" : "", e.batchingColor ? "#define USE_BATCHING_COLOR" : "", e.instancing ? "#define USE_INSTANCING" : "", e.instancingColor ? "#define USE_INSTANCING_COLOR" : "", e.instancingMorph ? "#define USE_INSTANCING_MORPH" : "", e.useFog && e.fog ? "#define USE_FOG" : "", e.useFog && e.fogExp2 ? "#define FOG_EXP2" : "", e.map ? "#define USE_MAP" : "", e.envMap ? "#define USE_ENVMAP" : "", e.envMap ? "#define " + h : "", e.lightMap ? "#define USE_LIGHTMAP" : "", e.aoMap ? "#define USE_AOMAP" : "", e.bumpMap ? "#define USE_BUMPMAP" : "", e.normalMap ? "#define USE_NORMALMAP" : "", e.normalMapObjectSpace ? "#define USE_NORMALMAP_OBJECTSPACE" : "", e.normalMapTangentSpace ? "#define USE_NORMALMAP_TANGENTSPACE" : "", e.displacementMap ? "#define USE_DISPLACEMENTMAP" : "", e.emissiveMap ? "#define USE_EMISSIVEMAP" : "", e.anisotropy ? "#define USE_ANISOTROPY" : "", e.anisotropyMap ? "#define USE_ANISOTROPYMAP" : "", e.clearcoatMap ? "#define USE_CLEARCOATMAP" : "", e.clearcoatRoughnessMap ? "#define USE_CLEARCOAT_ROUGHNESSMAP" : "", e.clearcoatNormalMap ? "#define USE_CLEARCOAT_NORMALMAP" : "", e.iridescenceMap ? "#define USE_IRIDESCENCEMAP" : "", e.iridescenceThicknessMap ? "#define USE_IRIDESCENCE_THICKNESSMAP" : "", e.specularMap ? "#define USE_SPECULARMAP" : "", e.specularColorMap ? "#define USE_SPECULAR_COLORMAP" : "", e.specularIntensityMap ? "#define USE_SPECULAR_INTENSITYMAP" : "", e.roughnessMap ? "#define USE_ROUGHNESSMAP" : "", e.metalnessMap ? "#define USE_METALNESSMAP" : "", e.alphaMap ? "#define USE_ALPHAMAP" : "", e.alphaHash ? "#define USE_ALPHAHASH" : "", e.transmission ? "#define USE_TRANSMISSION" : "", e.transmissionMap ? "#define USE_TRANSMISSIONMAP" : "", e.thicknessMap ? "#define USE_THICKNESSMAP" : "", e.sheenColorMap ? "#define USE_SHEEN_COLORMAP" : "", e.sheenRoughnessMap ? "#define USE_SHEEN_ROUGHNESSMAP" : "", e.mapUv ? "#define MAP_UV " + e.mapUv : "", e.alphaMapUv ? "#define ALPHAMAP_UV " + e.alphaMapUv : "", e.lightMapUv ? "#define LIGHTMAP_UV " + e.lightMapUv : "", e.aoMapUv ? "#define AOMAP_UV " + e.aoMapUv : "", e.emissiveMapUv ? "#define EMISSIVEMAP_UV " + e.emissiveMapUv : "", e.bumpMapUv ? "#define BUMPMAP_UV " + e.bumpMapUv : "", e.normalMapUv ? "#define NORMALMAP_UV " + e.normalMapUv : "", e.displacementMapUv ? "#define DISPLACEMENTMAP_UV " + e.displacementMapUv : "", e.metalnessMapUv ? "#define METALNESSMAP_UV " + e.metalnessMapUv : "", e.roughnessMapUv ? "#define ROUGHNESSMAP_UV " + e.roughnessMapUv : "", e.anisotropyMapUv ? "#define ANISOTROPYMAP_UV " + e.anisotropyMapUv : "", e.clearcoatMapUv ? "#define CLEARCOATMAP_UV " + e.clearcoatMapUv : "", e.clearcoatNormalMapUv ? "#define CLEARCOAT_NORMALMAP_UV " + e.clearcoatNormalMapUv : "", e.clearcoatRoughnessMapUv ? "#define CLEARCOAT_ROUGHNESSMAP_UV " + e.clearcoatRoughnessMapUv : "", e.iridescenceMapUv ? "#define IRIDESCENCEMAP_UV " + e.iridescenceMapUv : "", e.iridescenceThicknessMapUv ? "#define IRIDESCENCE_THICKNESSMAP_UV " + e.iridescenceThicknessMapUv : "", e.sheenColorMapUv ? "#define SHEEN_COLORMAP_UV " + e.sheenColorMapUv : "", e.sheenRoughnessMapUv ? "#define SHEEN_ROUGHNESSMAP_UV " + e.sheenRoughnessMapUv : "", e.specularMapUv ? "#define SPECULARMAP_UV " + e.specularMapUv : "", e.specularColorMapUv ? "#define SPECULAR_COLORMAP_UV " + e.specularColorMapUv : "", e.specularIntensityMapUv ? "#define SPECULAR_INTENSITYMAP_UV " + e.specularIntensityMapUv : "", e.transmissionMapUv ? "#define TRANSMISSIONMAP_UV " + e.transmissionMapUv : "", e.thicknessMapUv ? "#define THICKNESSMAP_UV " + e.thicknessMapUv : "", e.vertexTangents && e.flatShading === false ? "#define USE_TANGENT" : "", e.vertexColors ? "#define USE_COLOR" : "", e.vertexAlphas ? "#define USE_COLOR_ALPHA" : "", e.vertexUv1s ? "#define USE_UV1" : "", e.vertexUv2s ? "#define USE_UV2" : "", e.vertexUv3s ? "#define USE_UV3" : "", e.pointsUvs ? "#define USE_POINTS_UV" : "", e.flatShading ? "#define FLAT_SHADED" : "", e.skinning ? "#define USE_SKINNING" : "", e.morphTargets ? "#define USE_MORPHTARGETS" : "", e.morphNormals && e.flatShading === false ? "#define USE_MORPHNORMALS" : "", e.morphColors ? "#define USE_MORPHCOLORS" : "", e.morphTargetsCount > 0 ? "#define MORPHTARGETS_TEXTURE_STRIDE " + e.morphTextureStride : "", e.morphTargetsCount > 0 ? "#define MORPHTARGETS_COUNT " + e.morphTargetsCount : "", e.doubleSided ? "#define DOUBLE_SIDED" : "", e.flipSided ? "#define FLIP_SIDED" : "", e.shadowMapEnabled ? "#define USE_SHADOWMAP" : "", e.shadowMapEnabled ? "#define " + l : "", e.sizeAttenuation ? "#define USE_SIZEATTENUATION" : "", e.numLightProbes > 0 ? "#define USE_LIGHT_PROBES" : "", e.logarithmicDepthBuffer ? "#define USE_LOGDEPTHBUF" : "", e.reverseDepthBuffer ? "#define USE_REVERSEDEPTHBUF" : "", "uniform mat4 modelMatrix;", "uniform mat4 modelViewMatrix;", "uniform mat4 projectionMatrix;", "uniform mat4 viewMatrix;", "uniform mat3 normalMatrix;", "uniform vec3 cameraPosition;", "uniform bool isOrthographic;", "#ifdef USE_INSTANCING", "\tattribute mat4 instanceMatrix;", "#endif", "#ifdef USE_INSTANCING_COLOR", "\tattribute vec3 instanceColor;", "#endif", "#ifdef USE_INSTANCING_MORPH", "\tuniform sampler2D morphTexture;", "#endif", "attribute vec3 position;", "attribute vec3 normal;", "attribute vec2 uv;", "#ifdef USE_UV1", "\tattribute vec2 uv1;", "#endif", "#ifdef USE_UV2", "\tattribute vec2 uv2;", "#endif", "#ifdef USE_UV3", "\tattribute vec2 uv3;", "#endif", "#ifdef USE_TANGENT", "\tattribute vec4 tangent;", "#endif", "#if defined( USE_COLOR_ALPHA )", "\tattribute vec4 color;", "#elif defined( USE_COLOR )", "\tattribute vec3 color;", "#endif", "#ifdef USE_SKINNING", "\tattribute vec4 skinIndex;", "\tattribute vec4 skinWeight;", "#endif", `
`].filter($r).join(`
`), p = [Sp(e), "#define SHADER_TYPE " + e.shaderType, "#define SHADER_NAME " + e.shaderName, m, e.useFog && e.fog ? "#define USE_FOG" : "", e.useFog && e.fogExp2 ? "#define FOG_EXP2" : "", e.alphaToCoverage ? "#define ALPHA_TO_COVERAGE" : "", e.map ? "#define USE_MAP" : "", e.matcap ? "#define USE_MATCAP" : "", e.envMap ? "#define USE_ENVMAP" : "", e.envMap ? "#define " + c : "", e.envMap ? "#define " + h : "", e.envMap ? "#define " + u : "", d ? "#define CUBEUV_TEXEL_WIDTH " + d.texelWidth : "", d ? "#define CUBEUV_TEXEL_HEIGHT " + d.texelHeight : "", d ? "#define CUBEUV_MAX_MIP " + d.maxMip + ".0" : "", e.lightMap ? "#define USE_LIGHTMAP" : "", e.aoMap ? "#define USE_AOMAP" : "", e.bumpMap ? "#define USE_BUMPMAP" : "", e.normalMap ? "#define USE_NORMALMAP" : "", e.normalMapObjectSpace ? "#define USE_NORMALMAP_OBJECTSPACE" : "", e.normalMapTangentSpace ? "#define USE_NORMALMAP_TANGENTSPACE" : "", e.emissiveMap ? "#define USE_EMISSIVEMAP" : "", e.anisotropy ? "#define USE_ANISOTROPY" : "", e.anisotropyMap ? "#define USE_ANISOTROPYMAP" : "", e.clearcoat ? "#define USE_CLEARCOAT" : "", e.clearcoatMap ? "#define USE_CLEARCOATMAP" : "", e.clearcoatRoughnessMap ? "#define USE_CLEARCOAT_ROUGHNESSMAP" : "", e.clearcoatNormalMap ? "#define USE_CLEARCOAT_NORMALMAP" : "", e.dispersion ? "#define USE_DISPERSION" : "", e.iridescence ? "#define USE_IRIDESCENCE" : "", e.iridescenceMap ? "#define USE_IRIDESCENCEMAP" : "", e.iridescenceThicknessMap ? "#define USE_IRIDESCENCE_THICKNESSMAP" : "", e.specularMap ? "#define USE_SPECULARMAP" : "", e.specularColorMap ? "#define USE_SPECULAR_COLORMAP" : "", e.specularIntensityMap ? "#define USE_SPECULAR_INTENSITYMAP" : "", e.roughnessMap ? "#define USE_ROUGHNESSMAP" : "", e.metalnessMap ? "#define USE_METALNESSMAP" : "", e.alphaMap ? "#define USE_ALPHAMAP" : "", e.alphaTest ? "#define USE_ALPHATEST" : "", e.alphaHash ? "#define USE_ALPHAHASH" : "", e.sheen ? "#define USE_SHEEN" : "", e.sheenColorMap ? "#define USE_SHEEN_COLORMAP" : "", e.sheenRoughnessMap ? "#define USE_SHEEN_ROUGHNESSMAP" : "", e.transmission ? "#define USE_TRANSMISSION" : "", e.transmissionMap ? "#define USE_TRANSMISSIONMAP" : "", e.thicknessMap ? "#define USE_THICKNESSMAP" : "", e.vertexTangents && e.flatShading === false ? "#define USE_TANGENT" : "", e.vertexColors || e.instancingColor || e.batchingColor ? "#define USE_COLOR" : "", e.vertexAlphas ? "#define USE_COLOR_ALPHA" : "", e.vertexUv1s ? "#define USE_UV1" : "", e.vertexUv2s ? "#define USE_UV2" : "", e.vertexUv3s ? "#define USE_UV3" : "", e.pointsUvs ? "#define USE_POINTS_UV" : "", e.gradientMap ? "#define USE_GRADIENTMAP" : "", e.flatShading ? "#define FLAT_SHADED" : "", e.doubleSided ? "#define DOUBLE_SIDED" : "", e.flipSided ? "#define FLIP_SIDED" : "", e.shadowMapEnabled ? "#define USE_SHADOWMAP" : "", e.shadowMapEnabled ? "#define " + l : "", e.premultipliedAlpha ? "#define PREMULTIPLIED_ALPHA" : "", e.numLightProbes > 0 ? "#define USE_LIGHT_PROBES" : "", e.decodeVideoTexture ? "#define DECODE_VIDEO_TEXTURE" : "", e.decodeVideoTextureEmissive ? "#define DECODE_VIDEO_TEXTURE_EMISSIVE" : "", e.logarithmicDepthBuffer ? "#define USE_LOGDEPTHBUF" : "", e.reverseDepthBuffer ? "#define USE_REVERSEDEPTHBUF" : "", "uniform mat4 viewMatrix;", "uniform vec3 cameraPosition;", "uniform bool isOrthographic;", e.toneMapping !== qn ? "#define TONE_MAPPING" : "", e.toneMapping !== qn ? Jt.tonemapping_pars_fragment : "", e.toneMapping !== qn ? iy("toneMapping", e.toneMapping) : "", e.dithering ? "#define DITHERING" : "", e.opaque ? "#define OPAQUE" : "", Jt.colorspace_pars_fragment, ny("linearToOutputTexel", e.outputColorSpace), sy(), e.useDepthPacking ? "#define DEPTH_PACKING " + e.depthPacking : "", `
`].filter($r).join(`
`)), a = Iu(a), a = vp(a, e), a = yp(a, e), o = Iu(o), o = vp(o, e), o = yp(o, e), a = Mp(a), o = Mp(o), e.isRawShaderMaterial !== true && (y = `#version 300 es
`, g = [f, "#define attribute in", "#define varying out", "#define texture2D texture"].join(`
`) + `
` + g, p = ["#define varying in", e.glslVersion === fu ? "" : "layout(location = 0) out highp vec4 pc_fragColor;", e.glslVersion === fu ? "" : "#define gl_FragColor pc_fragColor", "#define gl_FragDepthEXT gl_FragDepth", "#define texture2D texture", "#define textureCube texture", "#define texture2DProj textureProj", "#define texture2DLodEXT textureLod", "#define texture2DProjLodEXT textureProjLod", "#define textureCubeLodEXT textureLod", "#define texture2DGradEXT textureGrad", "#define texture2DProjGradEXT textureProjGrad", "#define textureCubeGradEXT textureGrad"].join(`
`) + `
` + p);
    let v = y + g + a, x = y + p + o, R = gp(i, i.VERTEX_SHADER, v), T = gp(i, i.FRAGMENT_SHADER, x);
    i.attachShader(_, R), i.attachShader(_, T), e.index0AttributeName !== undefined ? i.bindAttribLocation(_, 0, e.index0AttributeName) : e.morphTargets === true && i.bindAttribLocation(_, 0, "position"), i.linkProgram(_);
    function I(L) {
      if (s34.debug.checkShaderErrors) {
        let B = i.getProgramInfoLog(_).trim(), O = i.getShaderInfoLog(R).trim(), V = i.getShaderInfoLog(T).trim(), Z = true, H = true;
        if (i.getProgramParameter(_, i.LINK_STATUS) === false)
          if (Z = false, typeof s34.debug.onShaderError == "function")
            s34.debug.onShaderError(i, _, R, T);
          else {
            let et = xp(i, R, "vertex"), G = xp(i, T, "fragment");
            console.error("THREE.WebGLProgram: Shader Error " + i.getError() + " - VALIDATE_STATUS " + i.getProgramParameter(_, i.VALIDATE_STATUS) + `

Material Name: ` + L.name + `
Material Type: ` + L.type + `

Program Info Log: ` + B + `
` + et + `
` + G);
          }
        else
          B !== "" ? console.warn("THREE.WebGLProgram: Program Info Log:", B) : (O === "" || V === "") && (H = false);
        H && (L.diagnostics = { runnable: Z, programLog: B, vertexShader: { log: O, prefix: g }, fragmentShader: { log: V, prefix: p } });
      }
      i.deleteShader(R), i.deleteShader(T), P = new zs(i, _), b = oy(i, _);
    }
    let P;
    this.getUniforms = function() {
      return P === undefined && I(this), P;
    };
    let b;
    this.getAttributes = function() {
      return b === undefined && I(this), b;
    };
    let M = e.rendererExtensionParallelShaderCompile === false;
    return this.isReady = function() {
      return M === false && (M = i.getProgramParameter(_, Qv)), M;
    }, this.destroy = function() {
      n.releaseStatesOfProgram(this), i.deleteProgram(_), this.program = undefined;
    }, this.type = e.shaderType, this.name = e.shaderName, this.id = jv++, this.cacheKey = t, this.usedTimes = 1, this.program = _, this.vertexShader = R, this.fragmentShader = T, this;
  }
  var vy = 0;
  var Pu = class {
    constructor() {
      this.shaderCache = new Map, this.materialCache = new Map;
    }
    update(t) {
      let { vertexShader: e, fragmentShader: n } = t, i = this._getShaderStage(e), r = this._getShaderStage(n), a = this._getShaderCacheForMaterial(t);
      return a.has(i) === false && (a.add(i), i.usedTimes++), a.has(r) === false && (a.add(r), r.usedTimes++), this;
    }
    remove(t) {
      let e = this.materialCache.get(t);
      for (let n of e)
        n.usedTimes--, n.usedTimes === 0 && this.shaderCache.delete(n.code);
      return this.materialCache.delete(t), this;
    }
    getVertexShaderID(t) {
      return this._getShaderStage(t.vertexShader).id;
    }
    getFragmentShaderID(t) {
      return this._getShaderStage(t.fragmentShader).id;
    }
    dispose() {
      this.shaderCache.clear(), this.materialCache.clear();
    }
    _getShaderCacheForMaterial(t) {
      let e = this.materialCache, n = e.get(t);
      return n === undefined && (n = new Set, e.set(t, n)), n;
    }
    _getShaderStage(t) {
      let e = this.shaderCache, n = e.get(t);
      return n === undefined && (n = new Lu(t), e.set(t, n)), n;
    }
  };
  var Lu = class {
    constructor(t) {
      this.id = vy++, this.code = t, this.usedTimes = 0;
    }
  };
  function yy(s34, t, e, n, i, r, a) {
    let o = new Ms, l = new Pu, c = new Set, h = [], u = i.logarithmicDepthBuffer, d = i.vertexTextures, f = i.precision, m = { MeshDepthMaterial: "depth", MeshDistanceMaterial: "distanceRGBA", MeshNormalMaterial: "normal", MeshBasicMaterial: "basic", MeshLambertMaterial: "lambert", MeshPhongMaterial: "phong", MeshToonMaterial: "toon", MeshStandardMaterial: "physical", MeshPhysicalMaterial: "physical", MeshMatcapMaterial: "matcap", LineBasicMaterial: "basic", LineDashedMaterial: "dashed", PointsMaterial: "points", ShadowMaterial: "shadow", SpriteMaterial: "sprite" };
    function _(b) {
      return c.add(b), b === 0 ? "uv" : `uv${b}`;
    }
    function g(b, M, L, B, O) {
      let V = B.fog, Z = O.geometry, H = b.isMeshStandardMaterial ? B.environment : null, et = (b.isMeshStandardMaterial ? e : t).get(b.envMap || H), G = et && et.mapping === Ps ? et.image.height : null, lt = m[b.type];
      b.precision !== null && (f = i.getMaxPrecision(b.precision), f !== b.precision && console.warn("THREE.WebGLProgram.getParameters:", b.precision, "not supported, using", f, "instead."));
      let gt = Z.morphAttributes.position || Z.morphAttributes.normal || Z.morphAttributes.color, bt = gt !== undefined ? gt.length : 0, Wt = 0;
      Z.morphAttributes.position !== undefined && (Wt = 1), Z.morphAttributes.normal !== undefined && (Wt = 2), Z.morphAttributes.color !== undefined && (Wt = 3);
      let Kt, q, rt, Rt;
      if (lt) {
        let se = Pn[lt];
        Kt = se.vertexShader, q = se.fragmentShader;
      } else
        Kt = b.vertexShader, q = b.fragmentShader, l.update(b), rt = l.getVertexShaderID(b), Rt = l.getFragmentShaderID(b);
      let pt = s34.getRenderTarget(), It = s34.state.buffers.depth.getReversed(), Yt = O.isInstancedMesh === true, Lt = O.isBatchedMesh === true, ce = !!b.map, jt = !!b.matcap, Zt = !!et, A = !!b.aoMap, at = !!b.lightMap, j = !!b.bumpMap, ot = !!b.normalMap, Y = !!b.displacementMap, xt = !!b.emissiveMap, nt = !!b.metalnessMap, vt = !!b.roughnessMap, Vt = b.anisotropy > 0, C = b.clearcoat > 0, S = b.dispersion > 0, F = b.iridescence > 0, W = b.sheen > 0, K = b.transmission > 0, X = Vt && !!b.anisotropyMap, wt = C && !!b.clearcoatMap, ct = C && !!b.clearcoatNormalMap, Et = C && !!b.clearcoatRoughnessMap, Ct = F && !!b.iridescenceMap, Q = F && !!b.iridescenceThicknessMap, yt = W && !!b.sheenColorMap, Nt = W && !!b.sheenRoughnessMap, Ut = !!b.specularMap, ht = !!b.specularColorMap, zt = !!b.specularIntensityMap, D = K && !!b.transmissionMap, dt = K && !!b.thicknessMap, tt = !!b.gradientMap, St = !!b.alphaMap, it = b.alphaTest > 0, J = !!b.alphaHash, Tt = !!b.extensions, Ht = qn;
      b.toneMapped && (pt === null || pt.isXRRenderTarget === true) && (Ht = s34.toneMapping);
      let he = { shaderID: lt, shaderType: b.type, shaderName: b.name, vertexShader: Kt, fragmentShader: q, defines: b.defines, customVertexShaderID: rt, customFragmentShaderID: Rt, isRawShaderMaterial: b.isRawShaderMaterial === true, glslVersion: b.glslVersion, precision: f, batching: Lt, batchingColor: Lt && O._colorsTexture !== null, instancing: Yt, instancingColor: Yt && O.instanceColor !== null, instancingMorph: Yt && O.morphTexture !== null, supportsVertexTextures: d, outputColorSpace: pt === null ? s34.outputColorSpace : pt.isXRRenderTarget === true ? pt.texture.colorSpace : Li, alphaToCoverage: !!b.alphaToCoverage, map: ce, matcap: jt, envMap: Zt, envMapMode: Zt && et.mapping, envMapCubeUVHeight: G, aoMap: A, lightMap: at, bumpMap: j, normalMap: ot, displacementMap: d && Y, emissiveMap: xt, normalMapObjectSpace: ot && b.normalMapType === Uf, normalMapTangentSpace: ot && b.normalMapType === hi, metalnessMap: nt, roughnessMap: vt, anisotropy: Vt, anisotropyMap: X, clearcoat: C, clearcoatMap: wt, clearcoatNormalMap: ct, clearcoatRoughnessMap: Et, dispersion: S, iridescence: F, iridescenceMap: Ct, iridescenceThicknessMap: Q, sheen: W, sheenColorMap: yt, sheenRoughnessMap: Nt, specularMap: Ut, specularColorMap: ht, specularIntensityMap: zt, transmission: K, transmissionMap: D, thicknessMap: dt, gradientMap: tt, opaque: b.transparent === false && b.blending === Ii && b.alphaToCoverage === false, alphaMap: St, alphaTest: it, alphaHash: J, combine: b.combine, mapUv: ce && _(b.map.channel), aoMapUv: A && _(b.aoMap.channel), lightMapUv: at && _(b.lightMap.channel), bumpMapUv: j && _(b.bumpMap.channel), normalMapUv: ot && _(b.normalMap.channel), displacementMapUv: Y && _(b.displacementMap.channel), emissiveMapUv: xt && _(b.emissiveMap.channel), metalnessMapUv: nt && _(b.metalnessMap.channel), roughnessMapUv: vt && _(b.roughnessMap.channel), anisotropyMapUv: X && _(b.anisotropyMap.channel), clearcoatMapUv: wt && _(b.clearcoatMap.channel), clearcoatNormalMapUv: ct && _(b.clearcoatNormalMap.channel), clearcoatRoughnessMapUv: Et && _(b.clearcoatRoughnessMap.channel), iridescenceMapUv: Ct && _(b.iridescenceMap.channel), iridescenceThicknessMapUv: Q && _(b.iridescenceThicknessMap.channel), sheenColorMapUv: yt && _(b.sheenColorMap.channel), sheenRoughnessMapUv: Nt && _(b.sheenRoughnessMap.channel), specularMapUv: Ut && _(b.specularMap.channel), specularColorMapUv: ht && _(b.specularColorMap.channel), specularIntensityMapUv: zt && _(b.specularIntensityMap.channel), transmissionMapUv: D && _(b.transmissionMap.channel), thicknessMapUv: dt && _(b.thicknessMap.channel), alphaMapUv: St && _(b.alphaMap.channel), vertexTangents: !!Z.attributes.tangent && (ot || Vt), vertexColors: b.vertexColors, vertexAlphas: b.vertexColors === true && !!Z.attributes.color && Z.attributes.color.itemSize === 4, pointsUvs: O.isPoints === true && !!Z.attributes.uv && (ce || St), fog: !!V, useFog: b.fog === true, fogExp2: !!V && V.isFogExp2, flatShading: b.flatShading === true && b.wireframe === false, sizeAttenuation: b.sizeAttenuation === true, logarithmicDepthBuffer: u, reverseDepthBuffer: It, skinning: O.isSkinnedMesh === true, morphTargets: Z.morphAttributes.position !== undefined, morphNormals: Z.morphAttributes.normal !== undefined, morphColors: Z.morphAttributes.color !== undefined, morphTargetsCount: bt, morphTextureStride: Wt, numDirLights: M.directional.length, numPointLights: M.point.length, numSpotLights: M.spot.length, numSpotLightMaps: M.spotLightMap.length, numRectAreaLights: M.rectArea.length, numHemiLights: M.hemi.length, numDirLightShadows: M.directionalShadowMap.length, numPointLightShadows: M.pointShadowMap.length, numSpotLightShadows: M.spotShadowMap.length, numSpotLightShadowsWithMaps: M.numSpotLightShadowsWithMaps, numLightProbes: M.numLightProbes, numClippingPlanes: a.numPlanes, numClipIntersection: a.numIntersection, dithering: b.dithering, shadowMapEnabled: s34.shadowMap.enabled && L.length > 0, shadowMapType: s34.shadowMap.type, toneMapping: Ht, decodeVideoTexture: ce && b.map.isVideoTexture === true && Qt.getTransfer(b.map.colorSpace) === ae, decodeVideoTextureEmissive: xt && b.emissiveMap.isVideoTexture === true && Qt.getTransfer(b.emissiveMap.colorSpace) === ae, premultipliedAlpha: b.premultipliedAlpha, doubleSided: b.side === Rn, flipSided: b.side === Ve, useDepthPacking: b.depthPacking >= 0, depthPacking: b.depthPacking || 0, index0AttributeName: b.index0AttributeName, extensionClipCullDistance: Tt && b.extensions.clipCullDistance === true && n.has("WEBGL_clip_cull_distance"), extensionMultiDraw: (Tt && b.extensions.multiDraw === true || Lt) && n.has("WEBGL_multi_draw"), rendererExtensionParallelShaderCompile: n.has("KHR_parallel_shader_compile"), customProgramCacheKey: b.customProgramCacheKey() };
      return he.vertexUv1s = c.has(1), he.vertexUv2s = c.has(2), he.vertexUv3s = c.has(3), c.clear(), he;
    }
    function p(b) {
      let M = [];
      if (b.shaderID ? M.push(b.shaderID) : (M.push(b.customVertexShaderID), M.push(b.customFragmentShaderID)), b.defines !== undefined)
        for (let L in b.defines)
          M.push(L), M.push(b.defines[L]);
      return b.isRawShaderMaterial === false && (y(M, b), v(M, b), M.push(s34.outputColorSpace)), M.push(b.customProgramCacheKey), M.join();
    }
    function y(b, M) {
      b.push(M.precision), b.push(M.outputColorSpace), b.push(M.envMapMode), b.push(M.envMapCubeUVHeight), b.push(M.mapUv), b.push(M.alphaMapUv), b.push(M.lightMapUv), b.push(M.aoMapUv), b.push(M.bumpMapUv), b.push(M.normalMapUv), b.push(M.displacementMapUv), b.push(M.emissiveMapUv), b.push(M.metalnessMapUv), b.push(M.roughnessMapUv), b.push(M.anisotropyMapUv), b.push(M.clearcoatMapUv), b.push(M.clearcoatNormalMapUv), b.push(M.clearcoatRoughnessMapUv), b.push(M.iridescenceMapUv), b.push(M.iridescenceThicknessMapUv), b.push(M.sheenColorMapUv), b.push(M.sheenRoughnessMapUv), b.push(M.specularMapUv), b.push(M.specularColorMapUv), b.push(M.specularIntensityMapUv), b.push(M.transmissionMapUv), b.push(M.thicknessMapUv), b.push(M.combine), b.push(M.fogExp2), b.push(M.sizeAttenuation), b.push(M.morphTargetsCount), b.push(M.morphAttributeCount), b.push(M.numDirLights), b.push(M.numPointLights), b.push(M.numSpotLights), b.push(M.numSpotLightMaps), b.push(M.numHemiLights), b.push(M.numRectAreaLights), b.push(M.numDirLightShadows), b.push(M.numPointLightShadows), b.push(M.numSpotLightShadows), b.push(M.numSpotLightShadowsWithMaps), b.push(M.numLightProbes), b.push(M.shadowMapType), b.push(M.toneMapping), b.push(M.numClippingPlanes), b.push(M.numClipIntersection), b.push(M.depthPacking);
    }
    function v(b, M) {
      o.disableAll(), M.supportsVertexTextures && o.enable(0), M.instancing && o.enable(1), M.instancingColor && o.enable(2), M.instancingMorph && o.enable(3), M.matcap && o.enable(4), M.envMap && o.enable(5), M.normalMapObjectSpace && o.enable(6), M.normalMapTangentSpace && o.enable(7), M.clearcoat && o.enable(8), M.iridescence && o.enable(9), M.alphaTest && o.enable(10), M.vertexColors && o.enable(11), M.vertexAlphas && o.enable(12), M.vertexUv1s && o.enable(13), M.vertexUv2s && o.enable(14), M.vertexUv3s && o.enable(15), M.vertexTangents && o.enable(16), M.anisotropy && o.enable(17), M.alphaHash && o.enable(18), M.batching && o.enable(19), M.dispersion && o.enable(20), M.batchingColor && o.enable(21), M.gradientMap && o.enable(22), b.push(o.mask), o.disableAll(), M.fog && o.enable(0), M.useFog && o.enable(1), M.flatShading && o.enable(2), M.logarithmicDepthBuffer && o.enable(3), M.reverseDepthBuffer && o.enable(4), M.skinning && o.enable(5), M.morphTargets && o.enable(6), M.morphNormals && o.enable(7), M.morphColors && o.enable(8), M.premultipliedAlpha && o.enable(9), M.shadowMapEnabled && o.enable(10), M.doubleSided && o.enable(11), M.flipSided && o.enable(12), M.useDepthPacking && o.enable(13), M.dithering && o.enable(14), M.transmission && o.enable(15), M.sheen && o.enable(16), M.opaque && o.enable(17), M.pointsUvs && o.enable(18), M.decodeVideoTexture && o.enable(19), M.decodeVideoTextureEmissive && o.enable(20), M.alphaToCoverage && o.enable(21), b.push(o.mask);
    }
    function x(b) {
      let M = m[b.type], L;
      if (M) {
        let B = Pn[M];
        L = Yf.clone(B.uniforms);
      } else
        L = b.uniforms;
      return L;
    }
    function R(b, M) {
      let L;
      for (let B = 0, O = h.length;B < O; B++) {
        let V = h[B];
        if (V.cacheKey === M) {
          L = V, ++L.usedTimes;
          break;
        }
      }
      return L === undefined && (L = new xy(s34, M, b, r), h.push(L)), L;
    }
    function T(b) {
      if (--b.usedTimes === 0) {
        let M = h.indexOf(b);
        h[M] = h[h.length - 1], h.pop(), b.destroy();
      }
    }
    function I(b) {
      l.remove(b);
    }
    function P() {
      l.dispose();
    }
    return { getParameters: g, getProgramCacheKey: p, getUniforms: x, acquireProgram: R, releaseProgram: T, releaseShaderCache: I, programs: h, dispose: P };
  }
  function My() {
    let s34 = new WeakMap;
    function t(a) {
      return s34.has(a);
    }
    function e(a) {
      let o = s34.get(a);
      return o === undefined && (o = {}, s34.set(a, o)), o;
    }
    function n(a) {
      s34.delete(a);
    }
    function i(a, o, l) {
      s34.get(a)[o] = l;
    }
    function r() {
      s34 = new WeakMap;
    }
    return { has: t, get: e, remove: n, update: i, dispose: r };
  }
  function Sy(s34, t) {
    return s34.groupOrder !== t.groupOrder ? s34.groupOrder - t.groupOrder : s34.renderOrder !== t.renderOrder ? s34.renderOrder - t.renderOrder : s34.material.id !== t.material.id ? s34.material.id - t.material.id : s34.z !== t.z ? s34.z - t.z : s34.id - t.id;
  }
  function bp(s34, t) {
    return s34.groupOrder !== t.groupOrder ? s34.groupOrder - t.groupOrder : s34.renderOrder !== t.renderOrder ? s34.renderOrder - t.renderOrder : s34.z !== t.z ? t.z - s34.z : s34.id - t.id;
  }
  function Ep() {
    let s34 = [], t = 0, e = [], n = [], i = [];
    function r() {
      t = 0, e.length = 0, n.length = 0, i.length = 0;
    }
    function a(u, d, f, m, _, g) {
      let p = s34[t];
      return p === undefined ? (p = { id: u.id, object: u, geometry: d, material: f, groupOrder: m, renderOrder: u.renderOrder, z: _, group: g }, s34[t] = p) : (p.id = u.id, p.object = u, p.geometry = d, p.material = f, p.groupOrder = m, p.renderOrder = u.renderOrder, p.z = _, p.group = g), t++, p;
    }
    function o(u, d, f, m, _, g) {
      let p = a(u, d, f, m, _, g);
      f.transmission > 0 ? n.push(p) : f.transparent === true ? i.push(p) : e.push(p);
    }
    function l(u, d, f, m, _, g) {
      let p = a(u, d, f, m, _, g);
      f.transmission > 0 ? n.unshift(p) : f.transparent === true ? i.unshift(p) : e.unshift(p);
    }
    function c(u, d) {
      e.length > 1 && e.sort(u || Sy), n.length > 1 && n.sort(d || bp), i.length > 1 && i.sort(d || bp);
    }
    function h() {
      for (let u = t, d = s34.length;u < d; u++) {
        let f = s34[u];
        if (f.id === null)
          break;
        f.id = null, f.object = null, f.geometry = null, f.material = null, f.group = null;
      }
    }
    return { opaque: e, transmissive: n, transparent: i, init: r, push: o, unshift: l, finish: h, sort: c };
  }
  function by() {
    let s34 = new WeakMap;
    function t(n, i) {
      let r = s34.get(n), a;
      return r === undefined ? (a = new Ep, s34.set(n, [a])) : i >= r.length ? (a = new Ep, r.push(a)) : a = r[i], a;
    }
    function e() {
      s34 = new WeakMap;
    }
    return { get: t, dispose: e };
  }
  function Ey() {
    let s34 = {};
    return { get: function(t) {
      if (s34[t.id] !== undefined)
        return s34[t.id];
      let e;
      switch (t.type) {
        case "DirectionalLight":
          e = { direction: new w, color: new mt };
          break;
        case "SpotLight":
          e = { position: new w, direction: new w, color: new mt, distance: 0, coneCos: 0, penumbraCos: 0, decay: 0 };
          break;
        case "PointLight":
          e = { position: new w, color: new mt, distance: 0, decay: 0 };
          break;
        case "HemisphereLight":
          e = { direction: new w, skyColor: new mt, groundColor: new mt };
          break;
        case "RectAreaLight":
          e = { color: new mt, position: new w, halfWidth: new w, halfHeight: new w };
          break;
      }
      return s34[t.id] = e, e;
    } };
  }
  function Ty() {
    let s34 = {};
    return { get: function(t) {
      if (s34[t.id] !== undefined)
        return s34[t.id];
      let e;
      switch (t.type) {
        case "DirectionalLight":
          e = { shadowIntensity: 1, shadowBias: 0, shadowNormalBias: 0, shadowRadius: 1, shadowMapSize: new $ };
          break;
        case "SpotLight":
          e = { shadowIntensity: 1, shadowBias: 0, shadowNormalBias: 0, shadowRadius: 1, shadowMapSize: new $ };
          break;
        case "PointLight":
          e = { shadowIntensity: 1, shadowBias: 0, shadowNormalBias: 0, shadowRadius: 1, shadowMapSize: new $, shadowCameraNear: 1, shadowCameraFar: 1000 };
          break;
      }
      return s34[t.id] = e, e;
    } };
  }
  var Ay = 0;
  function wy(s34, t) {
    return (t.castShadow ? 2 : 0) - (s34.castShadow ? 2 : 0) + (t.map ? 1 : 0) - (s34.map ? 1 : 0);
  }
  function Cy(s34) {
    let t = new Ey, e = Ty(), n = { version: 0, hash: { directionalLength: -1, pointLength: -1, spotLength: -1, rectAreaLength: -1, hemiLength: -1, numDirectionalShadows: -1, numPointShadows: -1, numSpotShadows: -1, numSpotMaps: -1, numLightProbes: -1 }, ambient: [0, 0, 0], probe: [], directional: [], directionalShadow: [], directionalShadowMap: [], directionalShadowMatrix: [], spot: [], spotLightMap: [], spotShadow: [], spotShadowMap: [], spotLightMatrix: [], rectArea: [], rectAreaLTC1: null, rectAreaLTC2: null, point: [], pointShadow: [], pointShadowMap: [], pointShadowMatrix: [], hemi: [], numSpotLightShadowsWithMaps: 0, numLightProbes: 0 };
    for (let c = 0;c < 9; c++)
      n.probe.push(new w);
    let i = new w, r = new Ft, a = new Ft;
    function o(c) {
      let h = 0, u = 0, d = 0;
      for (let b = 0;b < 9; b++)
        n.probe[b].set(0, 0, 0);
      let f = 0, m = 0, _ = 0, g = 0, p = 0, y = 0, v = 0, x = 0, R = 0, T = 0, I = 0;
      c.sort(wy);
      for (let b = 0, M = c.length;b < M; b++) {
        let L = c[b], B = L.color, O = L.intensity, V = L.distance, Z = L.shadow && L.shadow.map ? L.shadow.map.texture : null;
        if (L.isAmbientLight)
          h += B.r * O, u += B.g * O, d += B.b * O;
        else if (L.isLightProbe) {
          for (let H = 0;H < 9; H++)
            n.probe[H].addScaledVector(L.sh.coefficients[H], O);
          I++;
        } else if (L.isDirectionalLight) {
          let H = t.get(L);
          if (H.color.copy(L.color).multiplyScalar(L.intensity), L.castShadow) {
            let et = L.shadow, G = e.get(L);
            G.shadowIntensity = et.intensity, G.shadowBias = et.bias, G.shadowNormalBias = et.normalBias, G.shadowRadius = et.radius, G.shadowMapSize = et.mapSize, n.directionalShadow[f] = G, n.directionalShadowMap[f] = Z, n.directionalShadowMatrix[f] = L.shadow.matrix, y++;
          }
          n.directional[f] = H, f++;
        } else if (L.isSpotLight) {
          let H = t.get(L);
          H.position.setFromMatrixPosition(L.matrixWorld), H.color.copy(B).multiplyScalar(O), H.distance = V, H.coneCos = Math.cos(L.angle), H.penumbraCos = Math.cos(L.angle * (1 - L.penumbra)), H.decay = L.decay, n.spot[_] = H;
          let et = L.shadow;
          if (L.map && (n.spotLightMap[R] = L.map, R++, et.updateMatrices(L), L.castShadow && T++), n.spotLightMatrix[_] = et.matrix, L.castShadow) {
            let G = e.get(L);
            G.shadowIntensity = et.intensity, G.shadowBias = et.bias, G.shadowNormalBias = et.normalBias, G.shadowRadius = et.radius, G.shadowMapSize = et.mapSize, n.spotShadow[_] = G, n.spotShadowMap[_] = Z, x++;
          }
          _++;
        } else if (L.isRectAreaLight) {
          let H = t.get(L);
          H.color.copy(B).multiplyScalar(O), H.halfWidth.set(L.width * 0.5, 0, 0), H.halfHeight.set(0, L.height * 0.5, 0), n.rectArea[g] = H, g++;
        } else if (L.isPointLight) {
          let H = t.get(L);
          if (H.color.copy(L.color).multiplyScalar(L.intensity), H.distance = L.distance, H.decay = L.decay, L.castShadow) {
            let et = L.shadow, G = e.get(L);
            G.shadowIntensity = et.intensity, G.shadowBias = et.bias, G.shadowNormalBias = et.normalBias, G.shadowRadius = et.radius, G.shadowMapSize = et.mapSize, G.shadowCameraNear = et.camera.near, G.shadowCameraFar = et.camera.far, n.pointShadow[m] = G, n.pointShadowMap[m] = Z, n.pointShadowMatrix[m] = L.shadow.matrix, v++;
          }
          n.point[m] = H, m++;
        } else if (L.isHemisphereLight) {
          let H = t.get(L);
          H.skyColor.copy(L.color).multiplyScalar(O), H.groundColor.copy(L.groundColor).multiplyScalar(O), n.hemi[p] = H, p++;
        }
      }
      g > 0 && (s34.has("OES_texture_float_linear") === true ? (n.rectAreaLTC1 = ut.LTC_FLOAT_1, n.rectAreaLTC2 = ut.LTC_FLOAT_2) : (n.rectAreaLTC1 = ut.LTC_HALF_1, n.rectAreaLTC2 = ut.LTC_HALF_2)), n.ambient[0] = h, n.ambient[1] = u, n.ambient[2] = d;
      let P = n.hash;
      (P.directionalLength !== f || P.pointLength !== m || P.spotLength !== _ || P.rectAreaLength !== g || P.hemiLength !== p || P.numDirectionalShadows !== y || P.numPointShadows !== v || P.numSpotShadows !== x || P.numSpotMaps !== R || P.numLightProbes !== I) && (n.directional.length = f, n.spot.length = _, n.rectArea.length = g, n.point.length = m, n.hemi.length = p, n.directionalShadow.length = y, n.directionalShadowMap.length = y, n.pointShadow.length = v, n.pointShadowMap.length = v, n.spotShadow.length = x, n.spotShadowMap.length = x, n.directionalShadowMatrix.length = y, n.pointShadowMatrix.length = v, n.spotLightMatrix.length = x + R - T, n.spotLightMap.length = R, n.numSpotLightShadowsWithMaps = T, n.numLightProbes = I, P.directionalLength = f, P.pointLength = m, P.spotLength = _, P.rectAreaLength = g, P.hemiLength = p, P.numDirectionalShadows = y, P.numPointShadows = v, P.numSpotShadows = x, P.numSpotMaps = R, P.numLightProbes = I, n.version = Ay++);
    }
    function l(c, h) {
      let u = 0, d = 0, f = 0, m = 0, _ = 0, g = h.matrixWorldInverse;
      for (let p = 0, y = c.length;p < y; p++) {
        let v = c[p];
        if (v.isDirectionalLight) {
          let x = n.directional[u];
          x.direction.setFromMatrixPosition(v.matrixWorld), i.setFromMatrixPosition(v.target.matrixWorld), x.direction.sub(i), x.direction.transformDirection(g), u++;
        } else if (v.isSpotLight) {
          let x = n.spot[f];
          x.position.setFromMatrixPosition(v.matrixWorld), x.position.applyMatrix4(g), x.direction.setFromMatrixPosition(v.matrixWorld), i.setFromMatrixPosition(v.target.matrixWorld), x.direction.sub(i), x.direction.transformDirection(g), f++;
        } else if (v.isRectAreaLight) {
          let x = n.rectArea[m];
          x.position.setFromMatrixPosition(v.matrixWorld), x.position.applyMatrix4(g), a.identity(), r.copy(v.matrixWorld), r.premultiply(g), a.extractRotation(r), x.halfWidth.set(v.width * 0.5, 0, 0), x.halfHeight.set(0, v.height * 0.5, 0), x.halfWidth.applyMatrix4(a), x.halfHeight.applyMatrix4(a), m++;
        } else if (v.isPointLight) {
          let x = n.point[d];
          x.position.setFromMatrixPosition(v.matrixWorld), x.position.applyMatrix4(g), d++;
        } else if (v.isHemisphereLight) {
          let x = n.hemi[_];
          x.direction.setFromMatrixPosition(v.matrixWorld), x.direction.transformDirection(g), _++;
        }
      }
    }
    return { setup: o, setupView: l, state: n };
  }
  function Tp(s34) {
    let t = new Cy(s34), e = [], n = [];
    function i(h) {
      c.camera = h, e.length = 0, n.length = 0;
    }
    function r(h) {
      e.push(h);
    }
    function a(h) {
      n.push(h);
    }
    function o() {
      t.setup(e);
    }
    function l(h) {
      t.setupView(e, h);
    }
    let c = { lightsArray: e, shadowsArray: n, camera: null, lights: t, transmissionRenderTarget: {} };
    return { init: i, state: c, setupLights: o, setupLightsView: l, pushLight: r, pushShadow: a };
  }
  function Ry(s34) {
    let t = new WeakMap;
    function e(i, r = 0) {
      let a = t.get(i), o;
      return a === undefined ? (o = new Tp(s34), t.set(i, [o])) : r >= a.length ? (o = new Tp(s34), a.push(o)) : o = a[r], o;
    }
    function n() {
      t = new WeakMap;
    }
    return { get: e, dispose: n };
  }
  var Iy = `void main() {
	gl_Position = vec4( position, 1.0 );
}`;
  var Py = `uniform sampler2D shadow_pass;
uniform vec2 resolution;
uniform float radius;
#include <packing>
void main() {
	const float samples = float( VSM_SAMPLES );
	float mean = 0.0;
	float squared_mean = 0.0;
	float uvStride = samples <= 1.0 ? 0.0 : 2.0 / ( samples - 1.0 );
	float uvStart = samples <= 1.0 ? 0.0 : - 1.0;
	for ( float i = 0.0; i < samples; i ++ ) {
		float uvOffset = uvStart + i * uvStride;
		#ifdef HORIZONTAL_PASS
			vec2 distribution = unpackRGBATo2Half( texture2D( shadow_pass, ( gl_FragCoord.xy + vec2( uvOffset, 0.0 ) * radius ) / resolution ) );
			mean += distribution.x;
			squared_mean += distribution.y * distribution.y + distribution.x * distribution.x;
		#else
			float depth = unpackRGBAToDepth( texture2D( shadow_pass, ( gl_FragCoord.xy + vec2( 0.0, uvOffset ) * radius ) / resolution ) );
			mean += depth;
			squared_mean += depth * depth;
		#endif
	}
	mean = mean / samples;
	squared_mean = squared_mean / samples;
	float std_dev = sqrt( squared_mean - mean * mean );
	gl_FragColor = pack2HalfToRGBA( vec2( mean, std_dev ) );
}`;
  function Ly(s34, t, e) {
    let n = new oi, i = new $, r = new $, a = new te, o = new Lr({ depthPacking: Df }), l = new Dr, c = {}, h = e.maxTextureSize, u = { [Hn]: Ve, [Ve]: Hn, [Rn]: Rn }, d = new tn({ defines: { VSM_SAMPLES: 8 }, uniforms: { shadow_pass: { value: null }, resolution: { value: new $ }, radius: { value: 4 } }, vertexShader: Iy, fragmentShader: Py }), f = d.clone();
    f.defines.HORIZONTAL_PASS = 1;
    let m = new qt;
    m.setAttribute("position", new ie(new Float32Array([-1, -1, 0.5, 3, -1, 0.5, -1, 3, 0.5]), 3));
    let _ = new _e(m, d), g = this;
    this.enabled = false, this.autoUpdate = true, this.needsUpdate = false, this.type = jh;
    let p = this.type;
    this.render = function(T, I, P) {
      if (g.enabled === false || g.autoUpdate === false && g.needsUpdate === false || T.length === 0)
        return;
      let b = s34.getRenderTarget(), M = s34.getActiveCubeFace(), L = s34.getActiveMipmapLevel(), B = s34.state;
      B.setBlending(Xn), B.buffers.color.setClear(1, 1, 1, 1), B.buffers.depth.setTest(true), B.setScissorTest(false);
      let O = p !== Cn && this.type === Cn, V = p === Cn && this.type !== Cn;
      for (let Z = 0, H = T.length;Z < H; Z++) {
        let et = T[Z], G = et.shadow;
        if (G === undefined) {
          console.warn("THREE.WebGLShadowMap:", et, "has no shadow.");
          continue;
        }
        if (G.autoUpdate === false && G.needsUpdate === false)
          continue;
        i.copy(G.mapSize);
        let lt = G.getFrameExtents();
        if (i.multiply(lt), r.copy(G.mapSize), (i.x > h || i.y > h) && (i.x > h && (r.x = Math.floor(h / lt.x), i.x = r.x * lt.x, G.mapSize.x = r.x), i.y > h && (r.y = Math.floor(h / lt.y), i.y = r.y * lt.y, G.mapSize.y = r.y)), G.map === null || O === true || V === true) {
          let bt = this.type !== Cn ? { minFilter: Re, magFilter: Re } : {};
          G.map !== null && G.map.dispose(), G.map = new hn(i.x, i.y, bt), G.map.texture.name = et.name + ".shadowMap", G.camera.updateProjectionMatrix();
        }
        s34.setRenderTarget(G.map), s34.clear();
        let gt = G.getViewportCount();
        for (let bt = 0;bt < gt; bt++) {
          let Wt = G.getViewport(bt);
          a.set(r.x * Wt.x, r.y * Wt.y, r.x * Wt.z, r.y * Wt.w), B.viewport(a), G.updateMatrices(et, bt), n = G.getFrustum(), x(I, P, G.camera, et, this.type);
        }
        G.isPointLightShadow !== true && this.type === Cn && y(G, P), G.needsUpdate = false;
      }
      p = this.type, g.needsUpdate = false, s34.setRenderTarget(b, M, L);
    };
    function y(T, I) {
      let P = t.update(_);
      d.defines.VSM_SAMPLES !== T.blurSamples && (d.defines.VSM_SAMPLES = T.blurSamples, f.defines.VSM_SAMPLES = T.blurSamples, d.needsUpdate = true, f.needsUpdate = true), T.mapPass === null && (T.mapPass = new hn(i.x, i.y)), d.uniforms.shadow_pass.value = T.map.texture, d.uniforms.resolution.value = T.mapSize, d.uniforms.radius.value = T.radius, s34.setRenderTarget(T.mapPass), s34.clear(), s34.renderBufferDirect(I, null, P, d, _, null), f.uniforms.shadow_pass.value = T.mapPass.texture, f.uniforms.resolution.value = T.mapSize, f.uniforms.radius.value = T.radius, s34.setRenderTarget(T.map), s34.clear(), s34.renderBufferDirect(I, null, P, f, _, null);
    }
    function v(T, I, P, b) {
      let M = null, L = P.isPointLight === true ? T.customDistanceMaterial : T.customDepthMaterial;
      if (L !== undefined)
        M = L;
      else if (M = P.isPointLight === true ? l : o, s34.localClippingEnabled && I.clipShadows === true && Array.isArray(I.clippingPlanes) && I.clippingPlanes.length !== 0 || I.displacementMap && I.displacementScale !== 0 || I.alphaMap && I.alphaTest > 0 || I.map && I.alphaTest > 0 || I.alphaToCoverage === true) {
        let B = M.uuid, O = I.uuid, V = c[B];
        V === undefined && (V = {}, c[B] = V);
        let Z = V[O];
        Z === undefined && (Z = M.clone(), V[O] = Z, I.addEventListener("dispose", R)), M = Z;
      }
      if (M.visible = I.visible, M.wireframe = I.wireframe, b === Cn ? M.side = I.shadowSide !== null ? I.shadowSide : I.side : M.side = I.shadowSide !== null ? I.shadowSide : u[I.side], M.alphaMap = I.alphaMap, M.alphaTest = I.alphaToCoverage === true ? 0.5 : I.alphaTest, M.map = I.map, M.clipShadows = I.clipShadows, M.clippingPlanes = I.clippingPlanes, M.clipIntersection = I.clipIntersection, M.displacementMap = I.displacementMap, M.displacementScale = I.displacementScale, M.displacementBias = I.displacementBias, M.wireframeLinewidth = I.wireframeLinewidth, M.linewidth = I.linewidth, P.isPointLight === true && M.isMeshDistanceMaterial === true) {
        let B = s34.properties.get(M);
        B.light = P;
      }
      return M;
    }
    function x(T, I, P, b, M) {
      if (T.visible === false)
        return;
      if (T.layers.test(I.layers) && (T.isMesh || T.isLine || T.isPoints) && (T.castShadow || T.receiveShadow && M === Cn) && (!T.frustumCulled || n.intersectsObject(T))) {
        T.modelViewMatrix.multiplyMatrices(P.matrixWorldInverse, T.matrixWorld);
        let O = t.update(T), V = T.material;
        if (Array.isArray(V)) {
          let Z = O.groups;
          for (let H = 0, et = Z.length;H < et; H++) {
            let G = Z[H], lt = V[G.materialIndex];
            if (lt && lt.visible) {
              let gt = v(T, lt, b, M);
              T.onBeforeShadow(s34, T, I, P, O, gt, G), s34.renderBufferDirect(P, null, O, gt, T, G), T.onAfterShadow(s34, T, I, P, O, gt, G);
            }
          }
        } else if (V.visible) {
          let Z = v(T, V, b, M);
          T.onBeforeShadow(s34, T, I, P, O, Z, null), s34.renderBufferDirect(P, null, O, Z, T, null), T.onAfterShadow(s34, T, I, P, O, Z, null);
        }
      }
      let B = T.children;
      for (let O = 0, V = B.length;O < V; O++)
        x(B[O], I, P, b, M);
    }
    function R(T) {
      T.target.removeEventListener("dispose", R);
      for (let P in c) {
        let b = c[P], M = T.target.uuid;
        M in b && (b[M].dispose(), delete b[M]);
      }
    }
  }
  var Dy = { [sl]: rl, [al]: cl, [ol]: hl, [Pi]: ll, [rl]: sl, [cl]: al, [hl]: ol, [ll]: Pi };
  function Uy(s34, t) {
    function e() {
      let D = false, dt = new te, tt = null, St = new te(0, 0, 0, 0);
      return { setMask: function(it) {
        tt !== it && !D && (s34.colorMask(it, it, it, it), tt = it);
      }, setLocked: function(it) {
        D = it;
      }, setClear: function(it, J, Tt, Ht, he) {
        he === true && (it *= Ht, J *= Ht, Tt *= Ht), dt.set(it, J, Tt, Ht), St.equals(dt) === false && (s34.clearColor(it, J, Tt, Ht), St.copy(dt));
      }, reset: function() {
        D = false, tt = null, St.set(-1, 0, 0, 0);
      } };
    }
    function n() {
      let D = false, dt = false, tt = null, St = null, it = null;
      return { setReversed: function(J) {
        if (dt !== J) {
          let Tt = t.get("EXT_clip_control");
          J ? Tt.clipControlEXT(Tt.LOWER_LEFT_EXT, Tt.ZERO_TO_ONE_EXT) : Tt.clipControlEXT(Tt.LOWER_LEFT_EXT, Tt.NEGATIVE_ONE_TO_ONE_EXT), dt = J;
          let Ht = it;
          it = null, this.setClear(Ht);
        }
      }, getReversed: function() {
        return dt;
      }, setTest: function(J) {
        J ? pt(s34.DEPTH_TEST) : It(s34.DEPTH_TEST);
      }, setMask: function(J) {
        tt !== J && !D && (s34.depthMask(J), tt = J);
      }, setFunc: function(J) {
        if (dt && (J = Dy[J]), St !== J) {
          switch (J) {
            case sl:
              s34.depthFunc(s34.NEVER);
              break;
            case rl:
              s34.depthFunc(s34.ALWAYS);
              break;
            case al:
              s34.depthFunc(s34.LESS);
              break;
            case Pi:
              s34.depthFunc(s34.LEQUAL);
              break;
            case ol:
              s34.depthFunc(s34.EQUAL);
              break;
            case ll:
              s34.depthFunc(s34.GEQUAL);
              break;
            case cl:
              s34.depthFunc(s34.GREATER);
              break;
            case hl:
              s34.depthFunc(s34.NOTEQUAL);
              break;
            default:
              s34.depthFunc(s34.LEQUAL);
          }
          St = J;
        }
      }, setLocked: function(J) {
        D = J;
      }, setClear: function(J) {
        it !== J && (dt && (J = 1 - J), s34.clearDepth(J), it = J);
      }, reset: function() {
        D = false, tt = null, St = null, it = null, dt = false;
      } };
    }
    function i() {
      let D = false, dt = null, tt = null, St = null, it = null, J = null, Tt = null, Ht = null, he = null;
      return { setTest: function(se) {
        D || (se ? pt(s34.STENCIL_TEST) : It(s34.STENCIL_TEST));
      }, setMask: function(se) {
        dt !== se && !D && (s34.stencilMask(se), dt = se);
      }, setFunc: function(se, dn, Ln) {
        (tt !== se || St !== dn || it !== Ln) && (s34.stencilFunc(se, dn, Ln), tt = se, St = dn, it = Ln);
      }, setOp: function(se, dn, Ln) {
        (J !== se || Tt !== dn || Ht !== Ln) && (s34.stencilOp(se, dn, Ln), J = se, Tt = dn, Ht = Ln);
      }, setLocked: function(se) {
        D = se;
      }, setClear: function(se) {
        he !== se && (s34.clearStencil(se), he = se);
      }, reset: function() {
        D = false, dt = null, tt = null, St = null, it = null, J = null, Tt = null, Ht = null, he = null;
      } };
    }
    let r = new e, a = new n, o = new i, l = new WeakMap, c = new WeakMap, h = {}, u = {}, d = new WeakMap, f = [], m = null, _ = false, g = null, p = null, y = null, v = null, x = null, R = null, T = null, I = new mt(0, 0, 0), P = 0, b = false, M = null, L = null, B = null, O = null, V = null, Z = s34.getParameter(s34.MAX_COMBINED_TEXTURE_IMAGE_UNITS), H = false, et = 0, G = s34.getParameter(s34.VERSION);
    G.indexOf("WebGL") !== -1 ? (et = parseFloat(/^WebGL (\d)/.exec(G)[1]), H = et >= 1) : G.indexOf("OpenGL ES") !== -1 && (et = parseFloat(/^OpenGL ES (\d)/.exec(G)[1]), H = et >= 2);
    let lt = null, gt = {}, bt = s34.getParameter(s34.SCISSOR_BOX), Wt = s34.getParameter(s34.VIEWPORT), Kt = new te().fromArray(bt), q = new te().fromArray(Wt);
    function rt(D, dt, tt, St) {
      let it = new Uint8Array(4), J = s34.createTexture();
      s34.bindTexture(D, J), s34.texParameteri(D, s34.TEXTURE_MIN_FILTER, s34.NEAREST), s34.texParameteri(D, s34.TEXTURE_MAG_FILTER, s34.NEAREST);
      for (let Tt = 0;Tt < tt; Tt++)
        D === s34.TEXTURE_3D || D === s34.TEXTURE_2D_ARRAY ? s34.texImage3D(dt, 0, s34.RGBA, 1, 1, St, 0, s34.RGBA, s34.UNSIGNED_BYTE, it) : s34.texImage2D(dt + Tt, 0, s34.RGBA, 1, 1, 0, s34.RGBA, s34.UNSIGNED_BYTE, it);
      return J;
    }
    let Rt = {};
    Rt[s34.TEXTURE_2D] = rt(s34.TEXTURE_2D, s34.TEXTURE_2D, 1), Rt[s34.TEXTURE_CUBE_MAP] = rt(s34.TEXTURE_CUBE_MAP, s34.TEXTURE_CUBE_MAP_POSITIVE_X, 6), Rt[s34.TEXTURE_2D_ARRAY] = rt(s34.TEXTURE_2D_ARRAY, s34.TEXTURE_2D_ARRAY, 1, 1), Rt[s34.TEXTURE_3D] = rt(s34.TEXTURE_3D, s34.TEXTURE_3D, 1, 1), r.setClear(0, 0, 0, 1), a.setClear(1), o.setClear(0), pt(s34.DEPTH_TEST), a.setFunc(Pi), j(false), ot(Qh), pt(s34.CULL_FACE), A(Xn);
    function pt(D) {
      h[D] !== true && (s34.enable(D), h[D] = true);
    }
    function It(D) {
      h[D] !== false && (s34.disable(D), h[D] = false);
    }
    function Yt(D, dt) {
      return u[D] !== dt ? (s34.bindFramebuffer(D, dt), u[D] = dt, D === s34.DRAW_FRAMEBUFFER && (u[s34.FRAMEBUFFER] = dt), D === s34.FRAMEBUFFER && (u[s34.DRAW_FRAMEBUFFER] = dt), true) : false;
    }
    function Lt(D, dt) {
      let tt = f, St = false;
      if (D) {
        tt = d.get(dt), tt === undefined && (tt = [], d.set(dt, tt));
        let it = D.textures;
        if (tt.length !== it.length || tt[0] !== s34.COLOR_ATTACHMENT0) {
          for (let J = 0, Tt = it.length;J < Tt; J++)
            tt[J] = s34.COLOR_ATTACHMENT0 + J;
          tt.length = it.length, St = true;
        }
      } else
        tt[0] !== s34.BACK && (tt[0] = s34.BACK, St = true);
      St && s34.drawBuffers(tt);
    }
    function ce(D) {
      return m !== D ? (s34.useProgram(D), m = D, true) : false;
    }
    let jt = { [si]: s34.FUNC_ADD, [ef]: s34.FUNC_SUBTRACT, [nf]: s34.FUNC_REVERSE_SUBTRACT };
    jt[sf] = s34.MIN, jt[rf] = s34.MAX;
    let Zt = { [af]: s34.ZERO, [of]: s34.ONE, [lf]: s34.SRC_COLOR, [Ha]: s34.SRC_ALPHA, [pf]: s34.SRC_ALPHA_SATURATE, [df]: s34.DST_COLOR, [hf]: s34.DST_ALPHA, [cf]: s34.ONE_MINUS_SRC_COLOR, [Ga]: s34.ONE_MINUS_SRC_ALPHA, [ff]: s34.ONE_MINUS_DST_COLOR, [uf]: s34.ONE_MINUS_DST_ALPHA, [mf]: s34.CONSTANT_COLOR, [gf]: s34.ONE_MINUS_CONSTANT_COLOR, [_f]: s34.CONSTANT_ALPHA, [xf]: s34.ONE_MINUS_CONSTANT_ALPHA };
    function A(D, dt, tt, St, it, J, Tt, Ht, he, se) {
      if (D === Xn) {
        _ === true && (It(s34.BLEND), _ = false);
        return;
      }
      if (_ === false && (pt(s34.BLEND), _ = true), D !== tf) {
        if (D !== g || se !== b) {
          if ((p !== si || x !== si) && (s34.blendEquation(s34.FUNC_ADD), p = si, x = si), se)
            switch (D) {
              case Ii:
                s34.blendFuncSeparate(s34.ONE, s34.ONE_MINUS_SRC_ALPHA, s34.ONE, s34.ONE_MINUS_SRC_ALPHA);
                break;
              case tu:
                s34.blendFunc(s34.ONE, s34.ONE);
                break;
              case eu:
                s34.blendFuncSeparate(s34.ZERO, s34.ONE_MINUS_SRC_COLOR, s34.ZERO, s34.ONE);
                break;
              case nu:
                s34.blendFuncSeparate(s34.DST_COLOR, s34.ONE_MINUS_SRC_ALPHA, s34.ZERO, s34.ONE);
                break;
              default:
                console.error("THREE.WebGLState: Invalid blending: ", D);
                break;
            }
          else
            switch (D) {
              case Ii:
                s34.blendFuncSeparate(s34.SRC_ALPHA, s34.ONE_MINUS_SRC_ALPHA, s34.ONE, s34.ONE_MINUS_SRC_ALPHA);
                break;
              case tu:
                s34.blendFuncSeparate(s34.SRC_ALPHA, s34.ONE, s34.ONE, s34.ONE);
                break;
              case eu:
                console.error("THREE.WebGLState: SubtractiveBlending requires material.premultipliedAlpha = true");
                break;
              case nu:
                console.error("THREE.WebGLState: MultiplyBlending requires material.premultipliedAlpha = true");
                break;
              default:
                console.error("THREE.WebGLState: Invalid blending: ", D);
                break;
            }
          y = null, v = null, R = null, T = null, I.set(0, 0, 0), P = 0, g = D, b = se;
        }
        return;
      }
      it = it || dt, J = J || tt, Tt = Tt || St, (dt !== p || it !== x) && (s34.blendEquationSeparate(jt[dt], jt[it]), p = dt, x = it), (tt !== y || St !== v || J !== R || Tt !== T) && (s34.blendFuncSeparate(Zt[tt], Zt[St], Zt[J], Zt[Tt]), y = tt, v = St, R = J, T = Tt), (Ht.equals(I) === false || he !== P) && (s34.blendColor(Ht.r, Ht.g, Ht.b, he), I.copy(Ht), P = he), g = D, b = false;
    }
    function at(D, dt) {
      D.side === Rn ? It(s34.CULL_FACE) : pt(s34.CULL_FACE);
      let tt = D.side === Ve;
      dt && (tt = !tt), j(tt), D.blending === Ii && D.transparent === false ? A(Xn) : A(D.blending, D.blendEquation, D.blendSrc, D.blendDst, D.blendEquationAlpha, D.blendSrcAlpha, D.blendDstAlpha, D.blendColor, D.blendAlpha, D.premultipliedAlpha), a.setFunc(D.depthFunc), a.setTest(D.depthTest), a.setMask(D.depthWrite), r.setMask(D.colorWrite);
      let St = D.stencilWrite;
      o.setTest(St), St && (o.setMask(D.stencilWriteMask), o.setFunc(D.stencilFunc, D.stencilRef, D.stencilFuncMask), o.setOp(D.stencilFail, D.stencilZFail, D.stencilZPass)), xt(D.polygonOffset, D.polygonOffsetFactor, D.polygonOffsetUnits), D.alphaToCoverage === true ? pt(s34.SAMPLE_ALPHA_TO_COVERAGE) : It(s34.SAMPLE_ALPHA_TO_COVERAGE);
    }
    function j(D) {
      M !== D && (D ? s34.frontFace(s34.CW) : s34.frontFace(s34.CCW), M = D);
    }
    function ot(D) {
      D !== Kd ? (pt(s34.CULL_FACE), D !== L && (D === Qh ? s34.cullFace(s34.BACK) : D === Qd ? s34.cullFace(s34.FRONT) : s34.cullFace(s34.FRONT_AND_BACK))) : It(s34.CULL_FACE), L = D;
    }
    function Y(D) {
      D !== B && (H && s34.lineWidth(D), B = D);
    }
    function xt(D, dt, tt) {
      D ? (pt(s34.POLYGON_OFFSET_FILL), (O !== dt || V !== tt) && (s34.polygonOffset(dt, tt), O = dt, V = tt)) : It(s34.POLYGON_OFFSET_FILL);
    }
    function nt(D) {
      D ? pt(s34.SCISSOR_TEST) : It(s34.SCISSOR_TEST);
    }
    function vt(D) {
      D === undefined && (D = s34.TEXTURE0 + Z - 1), lt !== D && (s34.activeTexture(D), lt = D);
    }
    function Vt(D, dt, tt) {
      tt === undefined && (lt === null ? tt = s34.TEXTURE0 + Z - 1 : tt = lt);
      let St = gt[tt];
      St === undefined && (St = { type: undefined, texture: undefined }, gt[tt] = St), (St.type !== D || St.texture !== dt) && (lt !== tt && (s34.activeTexture(tt), lt = tt), s34.bindTexture(D, dt || Rt[D]), St.type = D, St.texture = dt);
    }
    function C() {
      let D = gt[lt];
      D !== undefined && D.type !== undefined && (s34.bindTexture(D.type, null), D.type = undefined, D.texture = undefined);
    }
    function S() {
      try {
        s34.compressedTexImage2D(...arguments);
      } catch (D) {
        console.error("THREE.WebGLState:", D);
      }
    }
    function F() {
      try {
        s34.compressedTexImage3D(...arguments);
      } catch (D) {
        console.error("THREE.WebGLState:", D);
      }
    }
    function W() {
      try {
        s34.texSubImage2D(...arguments);
      } catch (D) {
        console.error("THREE.WebGLState:", D);
      }
    }
    function K() {
      try {
        s34.texSubImage3D(...arguments);
      } catch (D) {
        console.error("THREE.WebGLState:", D);
      }
    }
    function X() {
      try {
        s34.compressedTexSubImage2D(...arguments);
      } catch (D) {
        console.error("THREE.WebGLState:", D);
      }
    }
    function wt() {
      try {
        s34.compressedTexSubImage3D(...arguments);
      } catch (D) {
        console.error("THREE.WebGLState:", D);
      }
    }
    function ct() {
      try {
        s34.texStorage2D(...arguments);
      } catch (D) {
        console.error("THREE.WebGLState:", D);
      }
    }
    function Et() {
      try {
        s34.texStorage3D(...arguments);
      } catch (D) {
        console.error("THREE.WebGLState:", D);
      }
    }
    function Ct() {
      try {
        s34.texImage2D(...arguments);
      } catch (D) {
        console.error("THREE.WebGLState:", D);
      }
    }
    function Q() {
      try {
        s34.texImage3D(...arguments);
      } catch (D) {
        console.error("THREE.WebGLState:", D);
      }
    }
    function yt(D) {
      Kt.equals(D) === false && (s34.scissor(D.x, D.y, D.z, D.w), Kt.copy(D));
    }
    function Nt(D) {
      q.equals(D) === false && (s34.viewport(D.x, D.y, D.z, D.w), q.copy(D));
    }
    function Ut(D, dt) {
      let tt = c.get(dt);
      tt === undefined && (tt = new WeakMap, c.set(dt, tt));
      let St = tt.get(D);
      St === undefined && (St = s34.getUniformBlockIndex(dt, D.name), tt.set(D, St));
    }
    function ht(D, dt) {
      let St = c.get(dt).get(D);
      l.get(dt) !== St && (s34.uniformBlockBinding(dt, St, D.__bindingPointIndex), l.set(dt, St));
    }
    function zt() {
      s34.disable(s34.BLEND), s34.disable(s34.CULL_FACE), s34.disable(s34.DEPTH_TEST), s34.disable(s34.POLYGON_OFFSET_FILL), s34.disable(s34.SCISSOR_TEST), s34.disable(s34.STENCIL_TEST), s34.disable(s34.SAMPLE_ALPHA_TO_COVERAGE), s34.blendEquation(s34.FUNC_ADD), s34.blendFunc(s34.ONE, s34.ZERO), s34.blendFuncSeparate(s34.ONE, s34.ZERO, s34.ONE, s34.ZERO), s34.blendColor(0, 0, 0, 0), s34.colorMask(true, true, true, true), s34.clearColor(0, 0, 0, 0), s34.depthMask(true), s34.depthFunc(s34.LESS), a.setReversed(false), s34.clearDepth(1), s34.stencilMask(4294967295), s34.stencilFunc(s34.ALWAYS, 0, 4294967295), s34.stencilOp(s34.KEEP, s34.KEEP, s34.KEEP), s34.clearStencil(0), s34.cullFace(s34.BACK), s34.frontFace(s34.CCW), s34.polygonOffset(0, 0), s34.activeTexture(s34.TEXTURE0), s34.bindFramebuffer(s34.FRAMEBUFFER, null), s34.bindFramebuffer(s34.DRAW_FRAMEBUFFER, null), s34.bindFramebuffer(s34.READ_FRAMEBUFFER, null), s34.useProgram(null), s34.lineWidth(1), s34.scissor(0, 0, s34.canvas.width, s34.canvas.height), s34.viewport(0, 0, s34.canvas.width, s34.canvas.height), h = {}, lt = null, gt = {}, u = {}, d = new WeakMap, f = [], m = null, _ = false, g = null, p = null, y = null, v = null, x = null, R = null, T = null, I = new mt(0, 0, 0), P = 0, b = false, M = null, L = null, B = null, O = null, V = null, Kt.set(0, 0, s34.canvas.width, s34.canvas.height), q.set(0, 0, s34.canvas.width, s34.canvas.height), r.reset(), a.reset(), o.reset();
    }
    return { buffers: { color: r, depth: a, stencil: o }, enable: pt, disable: It, bindFramebuffer: Yt, drawBuffers: Lt, useProgram: ce, setBlending: A, setMaterial: at, setFlipSided: j, setCullFace: ot, setLineWidth: Y, setPolygonOffset: xt, setScissorTest: nt, activeTexture: vt, bindTexture: Vt, unbindTexture: C, compressedTexImage2D: S, compressedTexImage3D: F, texImage2D: Ct, texImage3D: Q, updateUBOMapping: Ut, uniformBlockBinding: ht, texStorage2D: ct, texStorage3D: Et, texSubImage2D: W, texSubImage3D: K, compressedTexSubImage2D: X, compressedTexSubImage3D: wt, scissor: yt, viewport: Nt, reset: zt };
  }
  function Ny(s34, t, e, n, i, r, a) {
    let o = t.has("WEBGL_multisampled_render_to_texture") ? t.get("WEBGL_multisampled_render_to_texture") : null, l = typeof navigator > "u" ? false : /OculusBrowser/g.test(navigator.userAgent), c = new $, h = new WeakMap, u, d = new WeakMap, f = false;
    try {
      f = typeof OffscreenCanvas < "u" && new OffscreenCanvas(1, 1).getContext("2d") !== null;
    } catch {}
    function m(C, S) {
      return f ? new OffscreenCanvas(C, S) : xs("canvas");
    }
    function _(C, S, F) {
      let W = 1, K = Vt(C);
      if ((K.width > F || K.height > F) && (W = F / Math.max(K.width, K.height)), W < 1)
        if (typeof HTMLImageElement < "u" && C instanceof HTMLImageElement || typeof HTMLCanvasElement < "u" && C instanceof HTMLCanvasElement || typeof ImageBitmap < "u" && C instanceof ImageBitmap || typeof VideoFrame < "u" && C instanceof VideoFrame) {
          let X = Math.floor(W * K.width), wt = Math.floor(W * K.height);
          u === undefined && (u = m(X, wt));
          let ct = S ? m(X, wt) : u;
          return ct.width = X, ct.height = wt, ct.getContext("2d").drawImage(C, 0, 0, X, wt), console.warn("THREE.WebGLRenderer: Texture has been resized from (" + K.width + "x" + K.height + ") to (" + X + "x" + wt + ")."), ct;
        } else
          return "data" in C && console.warn("THREE.WebGLRenderer: Image in DataTexture is too big (" + K.width + "x" + K.height + ")."), C;
      return C;
    }
    function g(C) {
      return C.generateMipmaps;
    }
    function p(C) {
      s34.generateMipmap(C);
    }
    function y(C) {
      return C.isWebGLCubeRenderTarget ? s34.TEXTURE_CUBE_MAP : C.isWebGL3DRenderTarget ? s34.TEXTURE_3D : C.isWebGLArrayRenderTarget || C.isCompressedArrayTexture ? s34.TEXTURE_2D_ARRAY : s34.TEXTURE_2D;
    }
    function v(C, S, F, W, K = false) {
      if (C !== null) {
        if (s34[C] !== undefined)
          return s34[C];
        console.warn("THREE.WebGLRenderer: Attempt to use non-existing WebGL internal format '" + C + "'");
      }
      let X = S;
      if (S === s34.RED && (F === s34.FLOAT && (X = s34.R32F), F === s34.HALF_FLOAT && (X = s34.R16F), F === s34.UNSIGNED_BYTE && (X = s34.R8)), S === s34.RED_INTEGER && (F === s34.UNSIGNED_BYTE && (X = s34.R8UI), F === s34.UNSIGNED_SHORT && (X = s34.R16UI), F === s34.UNSIGNED_INT && (X = s34.R32UI), F === s34.BYTE && (X = s34.R8I), F === s34.SHORT && (X = s34.R16I), F === s34.INT && (X = s34.R32I)), S === s34.RG && (F === s34.FLOAT && (X = s34.RG32F), F === s34.HALF_FLOAT && (X = s34.RG16F), F === s34.UNSIGNED_BYTE && (X = s34.RG8)), S === s34.RG_INTEGER && (F === s34.UNSIGNED_BYTE && (X = s34.RG8UI), F === s34.UNSIGNED_SHORT && (X = s34.RG16UI), F === s34.UNSIGNED_INT && (X = s34.RG32UI), F === s34.BYTE && (X = s34.RG8I), F === s34.SHORT && (X = s34.RG16I), F === s34.INT && (X = s34.RG32I)), S === s34.RGB_INTEGER && (F === s34.UNSIGNED_BYTE && (X = s34.RGB8UI), F === s34.UNSIGNED_SHORT && (X = s34.RGB16UI), F === s34.UNSIGNED_INT && (X = s34.RGB32UI), F === s34.BYTE && (X = s34.RGB8I), F === s34.SHORT && (X = s34.RGB16I), F === s34.INT && (X = s34.RGB32I)), S === s34.RGBA_INTEGER && (F === s34.UNSIGNED_BYTE && (X = s34.RGBA8UI), F === s34.UNSIGNED_SHORT && (X = s34.RGBA16UI), F === s34.UNSIGNED_INT && (X = s34.RGBA32UI), F === s34.BYTE && (X = s34.RGBA8I), F === s34.SHORT && (X = s34.RGBA16I), F === s34.INT && (X = s34.RGBA32I)), S === s34.RGB && F === s34.UNSIGNED_INT_5_9_9_9_REV && (X = s34.RGB9_E5), S === s34.RGBA) {
        let wt = K ? cr : Qt.getTransfer(W);
        F === s34.FLOAT && (X = s34.RGBA32F), F === s34.HALF_FLOAT && (X = s34.RGBA16F), F === s34.UNSIGNED_BYTE && (X = wt === ae ? s34.SRGB8_ALPHA8 : s34.RGBA8), F === s34.UNSIGNED_SHORT_4_4_4_4 && (X = s34.RGBA4), F === s34.UNSIGNED_SHORT_5_5_5_1 && (X = s34.RGB5_A1);
      }
      return (X === s34.R16F || X === s34.R32F || X === s34.RG16F || X === s34.RG32F || X === s34.RGBA16F || X === s34.RGBA32F) && t.get("EXT_color_buffer_float"), X;
    }
    function x(C, S) {
      let F;
      return C ? S === null || S === Zn || S === Ns ? F = s34.DEPTH24_STENCIL8 : S === qe ? F = s34.DEPTH32F_STENCIL8 : S === Ds && (F = s34.DEPTH24_STENCIL8, console.warn("DepthTexture: 16 bit depth attachment is not supported with stencil. Using 24-bit attachment.")) : S === null || S === Zn || S === Ns ? F = s34.DEPTH_COMPONENT24 : S === qe ? F = s34.DEPTH_COMPONENT32F : S === Ds && (F = s34.DEPTH_COMPONENT16), F;
    }
    function R(C, S) {
      return g(C) === true || C.isFramebufferTexture && C.minFilter !== Re && C.minFilter !== Se ? Math.log2(Math.max(S.width, S.height)) + 1 : C.mipmaps !== undefined && C.mipmaps.length > 0 ? C.mipmaps.length : C.isCompressedTexture && Array.isArray(C.image) ? S.mipmaps.length : 1;
    }
    function T(C) {
      let S = C.target;
      S.removeEventListener("dispose", T), P(S), S.isVideoTexture && h.delete(S);
    }
    function I(C) {
      let S = C.target;
      S.removeEventListener("dispose", I), M(S);
    }
    function P(C) {
      let S = n.get(C);
      if (S.__webglInit === undefined)
        return;
      let F = C.source, W = d.get(F);
      if (W) {
        let K = W[S.__cacheKey];
        K.usedTimes--, K.usedTimes === 0 && b(C), Object.keys(W).length === 0 && d.delete(F);
      }
      n.remove(C);
    }
    function b(C) {
      let S = n.get(C);
      s34.deleteTexture(S.__webglTexture);
      let F = C.source, W = d.get(F);
      delete W[S.__cacheKey], a.memory.textures--;
    }
    function M(C) {
      let S = n.get(C);
      if (C.depthTexture && (C.depthTexture.dispose(), n.remove(C.depthTexture)), C.isWebGLCubeRenderTarget)
        for (let W = 0;W < 6; W++) {
          if (Array.isArray(S.__webglFramebuffer[W]))
            for (let K = 0;K < S.__webglFramebuffer[W].length; K++)
              s34.deleteFramebuffer(S.__webglFramebuffer[W][K]);
          else
            s34.deleteFramebuffer(S.__webglFramebuffer[W]);
          S.__webglDepthbuffer && s34.deleteRenderbuffer(S.__webglDepthbuffer[W]);
        }
      else {
        if (Array.isArray(S.__webglFramebuffer))
          for (let W = 0;W < S.__webglFramebuffer.length; W++)
            s34.deleteFramebuffer(S.__webglFramebuffer[W]);
        else
          s34.deleteFramebuffer(S.__webglFramebuffer);
        if (S.__webglDepthbuffer && s34.deleteRenderbuffer(S.__webglDepthbuffer), S.__webglMultisampledFramebuffer && s34.deleteFramebuffer(S.__webglMultisampledFramebuffer), S.__webglColorRenderbuffer)
          for (let W = 0;W < S.__webglColorRenderbuffer.length; W++)
            S.__webglColorRenderbuffer[W] && s34.deleteRenderbuffer(S.__webglColorRenderbuffer[W]);
        S.__webglDepthRenderbuffer && s34.deleteRenderbuffer(S.__webglDepthRenderbuffer);
      }
      let F = C.textures;
      for (let W = 0, K = F.length;W < K; W++) {
        let X = n.get(F[W]);
        X.__webglTexture && (s34.deleteTexture(X.__webglTexture), a.memory.textures--), n.remove(F[W]);
      }
      n.remove(C);
    }
    let L = 0;
    function B() {
      L = 0;
    }
    function O() {
      let C = L;
      return C >= i.maxTextures && console.warn("THREE.WebGLTextures: Trying to use " + C + " texture units while this GPU supports only " + i.maxTextures), L += 1, C;
    }
    function V(C) {
      let S = [];
      return S.push(C.wrapS), S.push(C.wrapT), S.push(C.wrapR || 0), S.push(C.magFilter), S.push(C.minFilter), S.push(C.anisotropy), S.push(C.internalFormat), S.push(C.format), S.push(C.type), S.push(C.generateMipmaps), S.push(C.premultiplyAlpha), S.push(C.flipY), S.push(C.unpackAlignment), S.push(C.colorSpace), S.join();
    }
    function Z(C, S) {
      let F = n.get(C);
      if (C.isVideoTexture && nt(C), C.isRenderTargetTexture === false && C.version > 0 && F.__version !== C.version) {
        let W = C.image;
        if (W === null)
          console.warn("THREE.WebGLRenderer: Texture marked for update but no image data found.");
        else if (W.complete === false)
          console.warn("THREE.WebGLRenderer: Texture marked for update but image is incomplete");
        else {
          Rt(F, C, S);
          return;
        }
      }
      e.bindTexture(s34.TEXTURE_2D, F.__webglTexture, s34.TEXTURE0 + S);
    }
    function H(C, S) {
      let F = n.get(C);
      if (C.version > 0 && F.__version !== C.version) {
        Rt(F, C, S);
        return;
      }
      e.bindTexture(s34.TEXTURE_2D_ARRAY, F.__webglTexture, s34.TEXTURE0 + S);
    }
    function et(C, S) {
      let F = n.get(C);
      if (C.version > 0 && F.__version !== C.version) {
        Rt(F, C, S);
        return;
      }
      e.bindTexture(s34.TEXTURE_3D, F.__webglTexture, s34.TEXTURE0 + S);
    }
    function G(C, S) {
      let F = n.get(C);
      if (C.version > 0 && F.__version !== C.version) {
        pt(F, C, S);
        return;
      }
      e.bindTexture(s34.TEXTURE_CUBE_MAP, F.__webglTexture, s34.TEXTURE0 + S);
    }
    let lt = { [rr]: s34.REPEAT, [an]: s34.CLAMP_TO_EDGE, [ar]: s34.MIRRORED_REPEAT }, gt = { [Re]: s34.NEAREST, [iu]: s34.NEAREST_MIPMAP_NEAREST, [Ls]: s34.NEAREST_MIPMAP_LINEAR, [Se]: s34.LINEAR, [Gr]: s34.LINEAR_MIPMAP_NEAREST, [In]: s34.LINEAR_MIPMAP_LINEAR }, bt = { [Nf]: s34.NEVER, [Vf]: s34.ALWAYS, [Ff]: s34.LESS, [du]: s34.LEQUAL, [Of]: s34.EQUAL, [kf]: s34.GEQUAL, [Bf]: s34.GREATER, [zf]: s34.NOTEQUAL };
    function Wt(C, S) {
      if (S.type === qe && t.has("OES_texture_float_linear") === false && (S.magFilter === Se || S.magFilter === Gr || S.magFilter === Ls || S.magFilter === In || S.minFilter === Se || S.minFilter === Gr || S.minFilter === Ls || S.minFilter === In) && console.warn("THREE.WebGLRenderer: Unable to use linear filtering with floating point textures. OES_texture_float_linear not supported on this device."), s34.texParameteri(C, s34.TEXTURE_WRAP_S, lt[S.wrapS]), s34.texParameteri(C, s34.TEXTURE_WRAP_T, lt[S.wrapT]), (C === s34.TEXTURE_3D || C === s34.TEXTURE_2D_ARRAY) && s34.texParameteri(C, s34.TEXTURE_WRAP_R, lt[S.wrapR]), s34.texParameteri(C, s34.TEXTURE_MAG_FILTER, gt[S.magFilter]), s34.texParameteri(C, s34.TEXTURE_MIN_FILTER, gt[S.minFilter]), S.compareFunction && (s34.texParameteri(C, s34.TEXTURE_COMPARE_MODE, s34.COMPARE_REF_TO_TEXTURE), s34.texParameteri(C, s34.TEXTURE_COMPARE_FUNC, bt[S.compareFunction])), t.has("EXT_texture_filter_anisotropic") === true) {
        if (S.magFilter === Re || S.minFilter !== Ls && S.minFilter !== In || S.type === qe && t.has("OES_texture_float_linear") === false)
          return;
        if (S.anisotropy > 1 || n.get(S).__currentAnisotropy) {
          let F = t.get("EXT_texture_filter_anisotropic");
          s34.texParameterf(C, F.TEXTURE_MAX_ANISOTROPY_EXT, Math.min(S.anisotropy, i.getMaxAnisotropy())), n.get(S).__currentAnisotropy = S.anisotropy;
        }
      }
    }
    function Kt(C, S) {
      let F = false;
      C.__webglInit === undefined && (C.__webglInit = true, S.addEventListener("dispose", T));
      let W = S.source, K = d.get(W);
      K === undefined && (K = {}, d.set(W, K));
      let X = V(S);
      if (X !== C.__cacheKey) {
        K[X] === undefined && (K[X] = { texture: s34.createTexture(), usedTimes: 0 }, a.memory.textures++, F = true), K[X].usedTimes++;
        let wt = K[C.__cacheKey];
        wt !== undefined && (K[C.__cacheKey].usedTimes--, wt.usedTimes === 0 && b(S)), C.__cacheKey = X, C.__webglTexture = K[X].texture;
      }
      return F;
    }
    function q(C, S, F) {
      return Math.floor(Math.floor(C / F) / S);
    }
    function rt(C, S, F, W) {
      let X = C.updateRanges;
      if (X.length === 0)
        e.texSubImage2D(s34.TEXTURE_2D, 0, 0, 0, S.width, S.height, F, W, S.data);
      else {
        X.sort((Q, yt) => Q.start - yt.start);
        let wt = 0;
        for (let Q = 1;Q < X.length; Q++) {
          let yt = X[wt], Nt = X[Q], Ut = yt.start + yt.count, ht = q(Nt.start, S.width, 4), zt = q(yt.start, S.width, 4);
          Nt.start <= Ut + 1 && ht === zt && q(Nt.start + Nt.count - 1, S.width, 4) === ht ? yt.count = Math.max(yt.count, Nt.start + Nt.count - yt.start) : (++wt, X[wt] = Nt);
        }
        X.length = wt + 1;
        let ct = s34.getParameter(s34.UNPACK_ROW_LENGTH), Et = s34.getParameter(s34.UNPACK_SKIP_PIXELS), Ct = s34.getParameter(s34.UNPACK_SKIP_ROWS);
        s34.pixelStorei(s34.UNPACK_ROW_LENGTH, S.width);
        for (let Q = 0, yt = X.length;Q < yt; Q++) {
          let Nt = X[Q], Ut = Math.floor(Nt.start / 4), ht = Math.ceil(Nt.count / 4), zt = Ut % S.width, D = Math.floor(Ut / S.width), dt = ht, tt = 1;
          s34.pixelStorei(s34.UNPACK_SKIP_PIXELS, zt), s34.pixelStorei(s34.UNPACK_SKIP_ROWS, D), e.texSubImage2D(s34.TEXTURE_2D, 0, zt, D, dt, tt, F, W, S.data);
        }
        C.clearUpdateRanges(), s34.pixelStorei(s34.UNPACK_ROW_LENGTH, ct), s34.pixelStorei(s34.UNPACK_SKIP_PIXELS, Et), s34.pixelStorei(s34.UNPACK_SKIP_ROWS, Ct);
      }
    }
    function Rt(C, S, F) {
      let W = s34.TEXTURE_2D;
      (S.isDataArrayTexture || S.isCompressedArrayTexture) && (W = s34.TEXTURE_2D_ARRAY), S.isData3DTexture && (W = s34.TEXTURE_3D);
      let K = Kt(C, S), X = S.source;
      e.bindTexture(W, C.__webglTexture, s34.TEXTURE0 + F);
      let wt = n.get(X);
      if (X.version !== wt.__version || K === true) {
        e.activeTexture(s34.TEXTURE0 + F);
        let ct = Qt.getPrimaries(Qt.workingColorSpace), Et = S.colorSpace === Jn ? null : Qt.getPrimaries(S.colorSpace), Ct = S.colorSpace === Jn || ct === Et ? s34.NONE : s34.BROWSER_DEFAULT_WEBGL;
        s34.pixelStorei(s34.UNPACK_FLIP_Y_WEBGL, S.flipY), s34.pixelStorei(s34.UNPACK_PREMULTIPLY_ALPHA_WEBGL, S.premultiplyAlpha), s34.pixelStorei(s34.UNPACK_ALIGNMENT, S.unpackAlignment), s34.pixelStorei(s34.UNPACK_COLORSPACE_CONVERSION_WEBGL, Ct);
        let Q = _(S.image, false, i.maxTextureSize);
        Q = vt(S, Q);
        let yt = r.convert(S.format, S.colorSpace), Nt = r.convert(S.type), Ut = v(S.internalFormat, yt, Nt, S.colorSpace, S.isVideoTexture);
        Wt(W, S);
        let ht, zt = S.mipmaps, D = S.isVideoTexture !== true, dt = wt.__version === undefined || K === true, tt = X.dataReady, St = R(S, Q);
        if (S.isDepthTexture)
          Ut = x(S.format === Fs, S.type), dt && (D ? e.texStorage2D(s34.TEXTURE_2D, 1, Ut, Q.width, Q.height) : e.texImage2D(s34.TEXTURE_2D, 0, Ut, Q.width, Q.height, 0, yt, Nt, null));
        else if (S.isDataTexture)
          if (zt.length > 0) {
            D && dt && e.texStorage2D(s34.TEXTURE_2D, St, Ut, zt[0].width, zt[0].height);
            for (let it = 0, J = zt.length;it < J; it++)
              ht = zt[it], D ? tt && e.texSubImage2D(s34.TEXTURE_2D, it, 0, 0, ht.width, ht.height, yt, Nt, ht.data) : e.texImage2D(s34.TEXTURE_2D, it, Ut, ht.width, ht.height, 0, yt, Nt, ht.data);
            S.generateMipmaps = false;
          } else
            D ? (dt && e.texStorage2D(s34.TEXTURE_2D, St, Ut, Q.width, Q.height), tt && rt(S, Q, yt, Nt)) : e.texImage2D(s34.TEXTURE_2D, 0, Ut, Q.width, Q.height, 0, yt, Nt, Q.data);
        else if (S.isCompressedTexture)
          if (S.isCompressedArrayTexture) {
            D && dt && e.texStorage3D(s34.TEXTURE_2D_ARRAY, St, Ut, zt[0].width, zt[0].height, Q.depth);
            for (let it = 0, J = zt.length;it < J; it++)
              if (ht = zt[it], S.format !== ke)
                if (yt !== null)
                  if (D) {
                    if (tt)
                      if (S.layerUpdates.size > 0) {
                        let Tt = Xl(ht.width, ht.height, S.format, S.type);
                        for (let Ht of S.layerUpdates) {
                          let he = ht.data.subarray(Ht * Tt / ht.data.BYTES_PER_ELEMENT, (Ht + 1) * Tt / ht.data.BYTES_PER_ELEMENT);
                          e.compressedTexSubImage3D(s34.TEXTURE_2D_ARRAY, it, 0, 0, Ht, ht.width, ht.height, 1, yt, he);
                        }
                        S.clearLayerUpdates();
                      } else
                        e.compressedTexSubImage3D(s34.TEXTURE_2D_ARRAY, it, 0, 0, 0, ht.width, ht.height, Q.depth, yt, ht.data);
                  } else
                    e.compressedTexImage3D(s34.TEXTURE_2D_ARRAY, it, Ut, ht.width, ht.height, Q.depth, 0, ht.data, 0, 0);
                else
                  console.warn("THREE.WebGLRenderer: Attempt to load unsupported compressed texture format in .uploadTexture()");
              else
                D ? tt && e.texSubImage3D(s34.TEXTURE_2D_ARRAY, it, 0, 0, 0, ht.width, ht.height, Q.depth, yt, Nt, ht.data) : e.texImage3D(s34.TEXTURE_2D_ARRAY, it, Ut, ht.width, ht.height, Q.depth, 0, yt, Nt, ht.data);
          } else {
            D && dt && e.texStorage2D(s34.TEXTURE_2D, St, Ut, zt[0].width, zt[0].height);
            for (let it = 0, J = zt.length;it < J; it++)
              ht = zt[it], S.format !== ke ? yt !== null ? D ? tt && e.compressedTexSubImage2D(s34.TEXTURE_2D, it, 0, 0, ht.width, ht.height, yt, ht.data) : e.compressedTexImage2D(s34.TEXTURE_2D, it, Ut, ht.width, ht.height, 0, ht.data) : console.warn("THREE.WebGLRenderer: Attempt to load unsupported compressed texture format in .uploadTexture()") : D ? tt && e.texSubImage2D(s34.TEXTURE_2D, it, 0, 0, ht.width, ht.height, yt, Nt, ht.data) : e.texImage2D(s34.TEXTURE_2D, it, Ut, ht.width, ht.height, 0, yt, Nt, ht.data);
          }
        else if (S.isDataArrayTexture)
          if (D) {
            if (dt && e.texStorage3D(s34.TEXTURE_2D_ARRAY, St, Ut, Q.width, Q.height, Q.depth), tt)
              if (S.layerUpdates.size > 0) {
                let it = Xl(Q.width, Q.height, S.format, S.type);
                for (let J of S.layerUpdates) {
                  let Tt = Q.data.subarray(J * it / Q.data.BYTES_PER_ELEMENT, (J + 1) * it / Q.data.BYTES_PER_ELEMENT);
                  e.texSubImage3D(s34.TEXTURE_2D_ARRAY, 0, 0, 0, J, Q.width, Q.height, 1, yt, Nt, Tt);
                }
                S.clearLayerUpdates();
              } else
                e.texSubImage3D(s34.TEXTURE_2D_ARRAY, 0, 0, 0, 0, Q.width, Q.height, Q.depth, yt, Nt, Q.data);
          } else
            e.texImage3D(s34.TEXTURE_2D_ARRAY, 0, Ut, Q.width, Q.height, Q.depth, 0, yt, Nt, Q.data);
        else if (S.isData3DTexture)
          D ? (dt && e.texStorage3D(s34.TEXTURE_3D, St, Ut, Q.width, Q.height, Q.depth), tt && e.texSubImage3D(s34.TEXTURE_3D, 0, 0, 0, 0, Q.width, Q.height, Q.depth, yt, Nt, Q.data)) : e.texImage3D(s34.TEXTURE_3D, 0, Ut, Q.width, Q.height, Q.depth, 0, yt, Nt, Q.data);
        else if (S.isFramebufferTexture) {
          if (dt)
            if (D)
              e.texStorage2D(s34.TEXTURE_2D, St, Ut, Q.width, Q.height);
            else {
              let { width: it, height: J } = Q;
              for (let Tt = 0;Tt < St; Tt++)
                e.texImage2D(s34.TEXTURE_2D, Tt, Ut, it, J, 0, yt, Nt, null), it >>= 1, J >>= 1;
            }
        } else if (zt.length > 0) {
          if (D && dt) {
            let it = Vt(zt[0]);
            e.texStorage2D(s34.TEXTURE_2D, St, Ut, it.width, it.height);
          }
          for (let it = 0, J = zt.length;it < J; it++)
            ht = zt[it], D ? tt && e.texSubImage2D(s34.TEXTURE_2D, it, 0, 0, yt, Nt, ht) : e.texImage2D(s34.TEXTURE_2D, it, Ut, yt, Nt, ht);
          S.generateMipmaps = false;
        } else if (D) {
          if (dt) {
            let it = Vt(Q);
            e.texStorage2D(s34.TEXTURE_2D, St, Ut, it.width, it.height);
          }
          tt && e.texSubImage2D(s34.TEXTURE_2D, 0, 0, 0, yt, Nt, Q);
        } else
          e.texImage2D(s34.TEXTURE_2D, 0, Ut, yt, Nt, Q);
        g(S) && p(W), wt.__version = X.version, S.onUpdate && S.onUpdate(S);
      }
      C.__version = S.version;
    }
    function pt(C, S, F) {
      if (S.image.length !== 6)
        return;
      let W = Kt(C, S), K = S.source;
      e.bindTexture(s34.TEXTURE_CUBE_MAP, C.__webglTexture, s34.TEXTURE0 + F);
      let X = n.get(K);
      if (K.version !== X.__version || W === true) {
        e.activeTexture(s34.TEXTURE0 + F);
        let wt = Qt.getPrimaries(Qt.workingColorSpace), ct = S.colorSpace === Jn ? null : Qt.getPrimaries(S.colorSpace), Et = S.colorSpace === Jn || wt === ct ? s34.NONE : s34.BROWSER_DEFAULT_WEBGL;
        s34.pixelStorei(s34.UNPACK_FLIP_Y_WEBGL, S.flipY), s34.pixelStorei(s34.UNPACK_PREMULTIPLY_ALPHA_WEBGL, S.premultiplyAlpha), s34.pixelStorei(s34.UNPACK_ALIGNMENT, S.unpackAlignment), s34.pixelStorei(s34.UNPACK_COLORSPACE_CONVERSION_WEBGL, Et);
        let Ct = S.isCompressedTexture || S.image[0].isCompressedTexture, Q = S.image[0] && S.image[0].isDataTexture, yt = [];
        for (let J = 0;J < 6; J++)
          !Ct && !Q ? yt[J] = _(S.image[J], true, i.maxCubemapSize) : yt[J] = Q ? S.image[J].image : S.image[J], yt[J] = vt(S, yt[J]);
        let Nt = yt[0], Ut = r.convert(S.format, S.colorSpace), ht = r.convert(S.type), zt = v(S.internalFormat, Ut, ht, S.colorSpace), D = S.isVideoTexture !== true, dt = X.__version === undefined || W === true, tt = K.dataReady, St = R(S, Nt);
        Wt(s34.TEXTURE_CUBE_MAP, S);
        let it;
        if (Ct) {
          D && dt && e.texStorage2D(s34.TEXTURE_CUBE_MAP, St, zt, Nt.width, Nt.height);
          for (let J = 0;J < 6; J++) {
            it = yt[J].mipmaps;
            for (let Tt = 0;Tt < it.length; Tt++) {
              let Ht = it[Tt];
              S.format !== ke ? Ut !== null ? D ? tt && e.compressedTexSubImage2D(s34.TEXTURE_CUBE_MAP_POSITIVE_X + J, Tt, 0, 0, Ht.width, Ht.height, Ut, Ht.data) : e.compressedTexImage2D(s34.TEXTURE_CUBE_MAP_POSITIVE_X + J, Tt, zt, Ht.width, Ht.height, 0, Ht.data) : console.warn("THREE.WebGLRenderer: Attempt to load unsupported compressed texture format in .setTextureCube()") : D ? tt && e.texSubImage2D(s34.TEXTURE_CUBE_MAP_POSITIVE_X + J, Tt, 0, 0, Ht.width, Ht.height, Ut, ht, Ht.data) : e.texImage2D(s34.TEXTURE_CUBE_MAP_POSITIVE_X + J, Tt, zt, Ht.width, Ht.height, 0, Ut, ht, Ht.data);
            }
          }
        } else {
          if (it = S.mipmaps, D && dt) {
            it.length > 0 && St++;
            let J = Vt(yt[0]);
            e.texStorage2D(s34.TEXTURE_CUBE_MAP, St, zt, J.width, J.height);
          }
          for (let J = 0;J < 6; J++)
            if (Q) {
              D ? tt && e.texSubImage2D(s34.TEXTURE_CUBE_MAP_POSITIVE_X + J, 0, 0, 0, yt[J].width, yt[J].height, Ut, ht, yt[J].data) : e.texImage2D(s34.TEXTURE_CUBE_MAP_POSITIVE_X + J, 0, zt, yt[J].width, yt[J].height, 0, Ut, ht, yt[J].data);
              for (let Tt = 0;Tt < it.length; Tt++) {
                let he = it[Tt].image[J].image;
                D ? tt && e.texSubImage2D(s34.TEXTURE_CUBE_MAP_POSITIVE_X + J, Tt + 1, 0, 0, he.width, he.height, Ut, ht, he.data) : e.texImage2D(s34.TEXTURE_CUBE_MAP_POSITIVE_X + J, Tt + 1, zt, he.width, he.height, 0, Ut, ht, he.data);
              }
            } else {
              D ? tt && e.texSubImage2D(s34.TEXTURE_CUBE_MAP_POSITIVE_X + J, 0, 0, 0, Ut, ht, yt[J]) : e.texImage2D(s34.TEXTURE_CUBE_MAP_POSITIVE_X + J, 0, zt, Ut, ht, yt[J]);
              for (let Tt = 0;Tt < it.length; Tt++) {
                let Ht = it[Tt];
                D ? tt && e.texSubImage2D(s34.TEXTURE_CUBE_MAP_POSITIVE_X + J, Tt + 1, 0, 0, Ut, ht, Ht.image[J]) : e.texImage2D(s34.TEXTURE_CUBE_MAP_POSITIVE_X + J, Tt + 1, zt, Ut, ht, Ht.image[J]);
              }
            }
        }
        g(S) && p(s34.TEXTURE_CUBE_MAP), X.__version = K.version, S.onUpdate && S.onUpdate(S);
      }
      C.__version = S.version;
    }
    function It(C, S, F, W, K, X) {
      let wt = r.convert(F.format, F.colorSpace), ct = r.convert(F.type), Et = v(F.internalFormat, wt, ct, F.colorSpace), Ct = n.get(S), Q = n.get(F);
      if (Q.__renderTarget = S, !Ct.__hasExternalTextures) {
        let yt = Math.max(1, S.width >> X), Nt = Math.max(1, S.height >> X);
        K === s34.TEXTURE_3D || K === s34.TEXTURE_2D_ARRAY ? e.texImage3D(K, X, Et, yt, Nt, S.depth, 0, wt, ct, null) : e.texImage2D(K, X, Et, yt, Nt, 0, wt, ct, null);
      }
      e.bindFramebuffer(s34.FRAMEBUFFER, C), xt(S) ? o.framebufferTexture2DMultisampleEXT(s34.FRAMEBUFFER, W, K, Q.__webglTexture, 0, Y(S)) : (K === s34.TEXTURE_2D || K >= s34.TEXTURE_CUBE_MAP_POSITIVE_X && K <= s34.TEXTURE_CUBE_MAP_NEGATIVE_Z) && s34.framebufferTexture2D(s34.FRAMEBUFFER, W, K, Q.__webglTexture, X), e.bindFramebuffer(s34.FRAMEBUFFER, null);
    }
    function Yt(C, S, F) {
      if (s34.bindRenderbuffer(s34.RENDERBUFFER, C), S.depthBuffer) {
        let W = S.depthTexture, K = W && W.isDepthTexture ? W.type : null, X = x(S.stencilBuffer, K), wt = S.stencilBuffer ? s34.DEPTH_STENCIL_ATTACHMENT : s34.DEPTH_ATTACHMENT, ct = Y(S);
        xt(S) ? o.renderbufferStorageMultisampleEXT(s34.RENDERBUFFER, ct, X, S.width, S.height) : F ? s34.renderbufferStorageMultisample(s34.RENDERBUFFER, ct, X, S.width, S.height) : s34.renderbufferStorage(s34.RENDERBUFFER, X, S.width, S.height), s34.framebufferRenderbuffer(s34.FRAMEBUFFER, wt, s34.RENDERBUFFER, C);
      } else {
        let W = S.textures;
        for (let K = 0;K < W.length; K++) {
          let X = W[K], wt = r.convert(X.format, X.colorSpace), ct = r.convert(X.type), Et = v(X.internalFormat, wt, ct, X.colorSpace), Ct = Y(S);
          F && xt(S) === false ? s34.renderbufferStorageMultisample(s34.RENDERBUFFER, Ct, Et, S.width, S.height) : xt(S) ? o.renderbufferStorageMultisampleEXT(s34.RENDERBUFFER, Ct, Et, S.width, S.height) : s34.renderbufferStorage(s34.RENDERBUFFER, Et, S.width, S.height);
        }
      }
      s34.bindRenderbuffer(s34.RENDERBUFFER, null);
    }
    function Lt(C, S) {
      if (S && S.isWebGLCubeRenderTarget)
        throw new Error("Depth Texture with cube render targets is not supported");
      if (e.bindFramebuffer(s34.FRAMEBUFFER, C), !(S.depthTexture && S.depthTexture.isDepthTexture))
        throw new Error("renderTarget.depthTexture must be an instance of THREE.DepthTexture");
      let W = n.get(S.depthTexture);
      W.__renderTarget = S, (!W.__webglTexture || S.depthTexture.image.width !== S.width || S.depthTexture.image.height !== S.height) && (S.depthTexture.image.width = S.width, S.depthTexture.image.height = S.height, S.depthTexture.needsUpdate = true), Z(S.depthTexture, 0);
      let K = W.__webglTexture, X = Y(S);
      if (S.depthTexture.format === _s)
        xt(S) ? o.framebufferTexture2DMultisampleEXT(s34.FRAMEBUFFER, s34.DEPTH_ATTACHMENT, s34.TEXTURE_2D, K, 0, X) : s34.framebufferTexture2D(s34.FRAMEBUFFER, s34.DEPTH_ATTACHMENT, s34.TEXTURE_2D, K, 0);
      else if (S.depthTexture.format === Fs)
        xt(S) ? o.framebufferTexture2DMultisampleEXT(s34.FRAMEBUFFER, s34.DEPTH_STENCIL_ATTACHMENT, s34.TEXTURE_2D, K, 0, X) : s34.framebufferTexture2D(s34.FRAMEBUFFER, s34.DEPTH_STENCIL_ATTACHMENT, s34.TEXTURE_2D, K, 0);
      else
        throw new Error("Unknown depthTexture format");
    }
    function ce(C) {
      let S = n.get(C), F = C.isWebGLCubeRenderTarget === true;
      if (S.__boundDepthTexture !== C.depthTexture) {
        let W = C.depthTexture;
        if (S.__depthDisposeCallback && S.__depthDisposeCallback(), W) {
          let K = () => {
            delete S.__boundDepthTexture, delete S.__depthDisposeCallback, W.removeEventListener("dispose", K);
          };
          W.addEventListener("dispose", K), S.__depthDisposeCallback = K;
        }
        S.__boundDepthTexture = W;
      }
      if (C.depthTexture && !S.__autoAllocateDepthBuffer) {
        if (F)
          throw new Error("target.depthTexture not supported in Cube render targets");
        let W = C.texture.mipmaps;
        W && W.length > 0 ? Lt(S.__webglFramebuffer[0], C) : Lt(S.__webglFramebuffer, C);
      } else if (F) {
        S.__webglDepthbuffer = [];
        for (let W = 0;W < 6; W++)
          if (e.bindFramebuffer(s34.FRAMEBUFFER, S.__webglFramebuffer[W]), S.__webglDepthbuffer[W] === undefined)
            S.__webglDepthbuffer[W] = s34.createRenderbuffer(), Yt(S.__webglDepthbuffer[W], C, false);
          else {
            let K = C.stencilBuffer ? s34.DEPTH_STENCIL_ATTACHMENT : s34.DEPTH_ATTACHMENT, X = S.__webglDepthbuffer[W];
            s34.bindRenderbuffer(s34.RENDERBUFFER, X), s34.framebufferRenderbuffer(s34.FRAMEBUFFER, K, s34.RENDERBUFFER, X);
          }
      } else {
        let W = C.texture.mipmaps;
        if (W && W.length > 0 ? e.bindFramebuffer(s34.FRAMEBUFFER, S.__webglFramebuffer[0]) : e.bindFramebuffer(s34.FRAMEBUFFER, S.__webglFramebuffer), S.__webglDepthbuffer === undefined)
          S.__webglDepthbuffer = s34.createRenderbuffer(), Yt(S.__webglDepthbuffer, C, false);
        else {
          let K = C.stencilBuffer ? s34.DEPTH_STENCIL_ATTACHMENT : s34.DEPTH_ATTACHMENT, X = S.__webglDepthbuffer;
          s34.bindRenderbuffer(s34.RENDERBUFFER, X), s34.framebufferRenderbuffer(s34.FRAMEBUFFER, K, s34.RENDERBUFFER, X);
        }
      }
      e.bindFramebuffer(s34.FRAMEBUFFER, null);
    }
    function jt(C, S, F) {
      let W = n.get(C);
      S !== undefined && It(W.__webglFramebuffer, C, C.texture, s34.COLOR_ATTACHMENT0, s34.TEXTURE_2D, 0), F !== undefined && ce(C);
    }
    function Zt(C) {
      let S = C.texture, F = n.get(C), W = n.get(S);
      C.addEventListener("dispose", I);
      let K = C.textures, X = C.isWebGLCubeRenderTarget === true, wt = K.length > 1;
      if (wt || (W.__webglTexture === undefined && (W.__webglTexture = s34.createTexture()), W.__version = S.version, a.memory.textures++), X) {
        F.__webglFramebuffer = [];
        for (let ct = 0;ct < 6; ct++)
          if (S.mipmaps && S.mipmaps.length > 0) {
            F.__webglFramebuffer[ct] = [];
            for (let Et = 0;Et < S.mipmaps.length; Et++)
              F.__webglFramebuffer[ct][Et] = s34.createFramebuffer();
          } else
            F.__webglFramebuffer[ct] = s34.createFramebuffer();
      } else {
        if (S.mipmaps && S.mipmaps.length > 0) {
          F.__webglFramebuffer = [];
          for (let ct = 0;ct < S.mipmaps.length; ct++)
            F.__webglFramebuffer[ct] = s34.createFramebuffer();
        } else
          F.__webglFramebuffer = s34.createFramebuffer();
        if (wt)
          for (let ct = 0, Et = K.length;ct < Et; ct++) {
            let Ct = n.get(K[ct]);
            Ct.__webglTexture === undefined && (Ct.__webglTexture = s34.createTexture(), a.memory.textures++);
          }
        if (C.samples > 0 && xt(C) === false) {
          F.__webglMultisampledFramebuffer = s34.createFramebuffer(), F.__webglColorRenderbuffer = [], e.bindFramebuffer(s34.FRAMEBUFFER, F.__webglMultisampledFramebuffer);
          for (let ct = 0;ct < K.length; ct++) {
            let Et = K[ct];
            F.__webglColorRenderbuffer[ct] = s34.createRenderbuffer(), s34.bindRenderbuffer(s34.RENDERBUFFER, F.__webglColorRenderbuffer[ct]);
            let Ct = r.convert(Et.format, Et.colorSpace), Q = r.convert(Et.type), yt = v(Et.internalFormat, Ct, Q, Et.colorSpace, C.isXRRenderTarget === true), Nt = Y(C);
            s34.renderbufferStorageMultisample(s34.RENDERBUFFER, Nt, yt, C.width, C.height), s34.framebufferRenderbuffer(s34.FRAMEBUFFER, s34.COLOR_ATTACHMENT0 + ct, s34.RENDERBUFFER, F.__webglColorRenderbuffer[ct]);
          }
          s34.bindRenderbuffer(s34.RENDERBUFFER, null), C.depthBuffer && (F.__webglDepthRenderbuffer = s34.createRenderbuffer(), Yt(F.__webglDepthRenderbuffer, C, true)), e.bindFramebuffer(s34.FRAMEBUFFER, null);
        }
      }
      if (X) {
        e.bindTexture(s34.TEXTURE_CUBE_MAP, W.__webglTexture), Wt(s34.TEXTURE_CUBE_MAP, S);
        for (let ct = 0;ct < 6; ct++)
          if (S.mipmaps && S.mipmaps.length > 0)
            for (let Et = 0;Et < S.mipmaps.length; Et++)
              It(F.__webglFramebuffer[ct][Et], C, S, s34.COLOR_ATTACHMENT0, s34.TEXTURE_CUBE_MAP_POSITIVE_X + ct, Et);
          else
            It(F.__webglFramebuffer[ct], C, S, s34.COLOR_ATTACHMENT0, s34.TEXTURE_CUBE_MAP_POSITIVE_X + ct, 0);
        g(S) && p(s34.TEXTURE_CUBE_MAP), e.unbindTexture();
      } else if (wt) {
        for (let ct = 0, Et = K.length;ct < Et; ct++) {
          let Ct = K[ct], Q = n.get(Ct);
          e.bindTexture(s34.TEXTURE_2D, Q.__webglTexture), Wt(s34.TEXTURE_2D, Ct), It(F.__webglFramebuffer, C, Ct, s34.COLOR_ATTACHMENT0 + ct, s34.TEXTURE_2D, 0), g(Ct) && p(s34.TEXTURE_2D);
        }
        e.unbindTexture();
      } else {
        let ct = s34.TEXTURE_2D;
        if ((C.isWebGL3DRenderTarget || C.isWebGLArrayRenderTarget) && (ct = C.isWebGL3DRenderTarget ? s34.TEXTURE_3D : s34.TEXTURE_2D_ARRAY), e.bindTexture(ct, W.__webglTexture), Wt(ct, S), S.mipmaps && S.mipmaps.length > 0)
          for (let Et = 0;Et < S.mipmaps.length; Et++)
            It(F.__webglFramebuffer[Et], C, S, s34.COLOR_ATTACHMENT0, ct, Et);
        else
          It(F.__webglFramebuffer, C, S, s34.COLOR_ATTACHMENT0, ct, 0);
        g(S) && p(ct), e.unbindTexture();
      }
      C.depthBuffer && ce(C);
    }
    function A(C) {
      let S = C.textures;
      for (let F = 0, W = S.length;F < W; F++) {
        let K = S[F];
        if (g(K)) {
          let X = y(C), wt = n.get(K).__webglTexture;
          e.bindTexture(X, wt), p(X), e.unbindTexture();
        }
      }
    }
    let at = [], j = [];
    function ot(C) {
      if (C.samples > 0) {
        if (xt(C) === false) {
          let { textures: S, width: F, height: W } = C, K = s34.COLOR_BUFFER_BIT, X = C.stencilBuffer ? s34.DEPTH_STENCIL_ATTACHMENT : s34.DEPTH_ATTACHMENT, wt = n.get(C), ct = S.length > 1;
          if (ct)
            for (let Ct = 0;Ct < S.length; Ct++)
              e.bindFramebuffer(s34.FRAMEBUFFER, wt.__webglMultisampledFramebuffer), s34.framebufferRenderbuffer(s34.FRAMEBUFFER, s34.COLOR_ATTACHMENT0 + Ct, s34.RENDERBUFFER, null), e.bindFramebuffer(s34.FRAMEBUFFER, wt.__webglFramebuffer), s34.framebufferTexture2D(s34.DRAW_FRAMEBUFFER, s34.COLOR_ATTACHMENT0 + Ct, s34.TEXTURE_2D, null, 0);
          e.bindFramebuffer(s34.READ_FRAMEBUFFER, wt.__webglMultisampledFramebuffer);
          let Et = C.texture.mipmaps;
          Et && Et.length > 0 ? e.bindFramebuffer(s34.DRAW_FRAMEBUFFER, wt.__webglFramebuffer[0]) : e.bindFramebuffer(s34.DRAW_FRAMEBUFFER, wt.__webglFramebuffer);
          for (let Ct = 0;Ct < S.length; Ct++) {
            if (C.resolveDepthBuffer && (C.depthBuffer && (K |= s34.DEPTH_BUFFER_BIT), C.stencilBuffer && C.resolveStencilBuffer && (K |= s34.STENCIL_BUFFER_BIT)), ct) {
              s34.framebufferRenderbuffer(s34.READ_FRAMEBUFFER, s34.COLOR_ATTACHMENT0, s34.RENDERBUFFER, wt.__webglColorRenderbuffer[Ct]);
              let Q = n.get(S[Ct]).__webglTexture;
              s34.framebufferTexture2D(s34.DRAW_FRAMEBUFFER, s34.COLOR_ATTACHMENT0, s34.TEXTURE_2D, Q, 0);
            }
            s34.blitFramebuffer(0, 0, F, W, 0, 0, F, W, K, s34.NEAREST), l === true && (at.length = 0, j.length = 0, at.push(s34.COLOR_ATTACHMENT0 + Ct), C.depthBuffer && C.resolveDepthBuffer === false && (at.push(X), j.push(X), s34.invalidateFramebuffer(s34.DRAW_FRAMEBUFFER, j)), s34.invalidateFramebuffer(s34.READ_FRAMEBUFFER, at));
          }
          if (e.bindFramebuffer(s34.READ_FRAMEBUFFER, null), e.bindFramebuffer(s34.DRAW_FRAMEBUFFER, null), ct)
            for (let Ct = 0;Ct < S.length; Ct++) {
              e.bindFramebuffer(s34.FRAMEBUFFER, wt.__webglMultisampledFramebuffer), s34.framebufferRenderbuffer(s34.FRAMEBUFFER, s34.COLOR_ATTACHMENT0 + Ct, s34.RENDERBUFFER, wt.__webglColorRenderbuffer[Ct]);
              let Q = n.get(S[Ct]).__webglTexture;
              e.bindFramebuffer(s34.FRAMEBUFFER, wt.__webglFramebuffer), s34.framebufferTexture2D(s34.DRAW_FRAMEBUFFER, s34.COLOR_ATTACHMENT0 + Ct, s34.TEXTURE_2D, Q, 0);
            }
          e.bindFramebuffer(s34.DRAW_FRAMEBUFFER, wt.__webglMultisampledFramebuffer);
        } else if (C.depthBuffer && C.resolveDepthBuffer === false && l) {
          let S = C.stencilBuffer ? s34.DEPTH_STENCIL_ATTACHMENT : s34.DEPTH_ATTACHMENT;
          s34.invalidateFramebuffer(s34.DRAW_FRAMEBUFFER, [S]);
        }
      }
    }
    function Y(C) {
      return Math.min(i.maxSamples, C.samples);
    }
    function xt(C) {
      let S = n.get(C);
      return C.samples > 0 && t.has("WEBGL_multisampled_render_to_texture") === true && S.__useRenderToTexture !== false;
    }
    function nt(C) {
      let S = a.render.frame;
      h.get(C) !== S && (h.set(C, S), C.update());
    }
    function vt(C, S) {
      let { colorSpace: F, format: W, type: K } = C;
      return C.isCompressedTexture === true || C.isVideoTexture === true || F !== Li && F !== Jn && (Qt.getTransfer(F) === ae ? (W !== ke || K !== xn) && console.warn("THREE.WebGLTextures: sRGB encoded textures have to use RGBAFormat and UnsignedByteType.") : console.error("THREE.WebGLTextures: Unsupported texture color space:", F)), S;
    }
    function Vt(C) {
      return typeof HTMLImageElement < "u" && C instanceof HTMLImageElement ? (c.width = C.naturalWidth || C.width, c.height = C.naturalHeight || C.height) : typeof VideoFrame < "u" && C instanceof VideoFrame ? (c.width = C.displayWidth, c.height = C.displayHeight) : (c.width = C.width, c.height = C.height), c;
    }
    this.allocateTextureUnit = O, this.resetTextureUnits = B, this.setTexture2D = Z, this.setTexture2DArray = H, this.setTexture3D = et, this.setTextureCube = G, this.rebindTextures = jt, this.setupRenderTarget = Zt, this.updateRenderTargetMipmap = A, this.updateMultisampleRenderTarget = ot, this.setupDepthRenderbuffer = ce, this.setupFrameBufferTexture = It, this.useMultisampledRTT = xt;
  }
  function Fy(s34, t) {
    function e(n, i = Jn) {
      let r, a = Qt.getTransfer(i);
      if (n === xn)
        return s34.UNSIGNED_BYTE;
      if (n === fl)
        return s34.UNSIGNED_SHORT_4_4_4_4;
      if (n === pl)
        return s34.UNSIGNED_SHORT_5_5_5_1;
      if (n === au)
        return s34.UNSIGNED_INT_5_9_9_9_REV;
      if (n === su)
        return s34.BYTE;
      if (n === ru)
        return s34.SHORT;
      if (n === Ds)
        return s34.UNSIGNED_SHORT;
      if (n === dl)
        return s34.INT;
      if (n === Zn)
        return s34.UNSIGNED_INT;
      if (n === qe)
        return s34.FLOAT;
      if (n === Us)
        return s34.HALF_FLOAT;
      if (n === ou)
        return s34.ALPHA;
      if (n === lu)
        return s34.RGB;
      if (n === ke)
        return s34.RGBA;
      if (n === _s)
        return s34.DEPTH_COMPONENT;
      if (n === Fs)
        return s34.DEPTH_STENCIL;
      if (n === ml)
        return s34.RED;
      if (n === Wr)
        return s34.RED_INTEGER;
      if (n === cu)
        return s34.RG;
      if (n === gl)
        return s34.RG_INTEGER;
      if (n === _l)
        return s34.RGBA_INTEGER;
      if (n === Xr || n === qr || n === Yr || n === Zr)
        if (a === ae)
          if (r = t.get("WEBGL_compressed_texture_s3tc_srgb"), r !== null) {
            if (n === Xr)
              return r.COMPRESSED_SRGB_S3TC_DXT1_EXT;
            if (n === qr)
              return r.COMPRESSED_SRGB_ALPHA_S3TC_DXT1_EXT;
            if (n === Yr)
              return r.COMPRESSED_SRGB_ALPHA_S3TC_DXT3_EXT;
            if (n === Zr)
              return r.COMPRESSED_SRGB_ALPHA_S3TC_DXT5_EXT;
          } else
            return null;
        else if (r = t.get("WEBGL_compressed_texture_s3tc"), r !== null) {
          if (n === Xr)
            return r.COMPRESSED_RGB_S3TC_DXT1_EXT;
          if (n === qr)
            return r.COMPRESSED_RGBA_S3TC_DXT1_EXT;
          if (n === Yr)
            return r.COMPRESSED_RGBA_S3TC_DXT3_EXT;
          if (n === Zr)
            return r.COMPRESSED_RGBA_S3TC_DXT5_EXT;
        } else
          return null;
      if (n === xl || n === vl || n === yl || n === Ml)
        if (r = t.get("WEBGL_compressed_texture_pvrtc"), r !== null) {
          if (n === xl)
            return r.COMPRESSED_RGB_PVRTC_4BPPV1_IMG;
          if (n === vl)
            return r.COMPRESSED_RGB_PVRTC_2BPPV1_IMG;
          if (n === yl)
            return r.COMPRESSED_RGBA_PVRTC_4BPPV1_IMG;
          if (n === Ml)
            return r.COMPRESSED_RGBA_PVRTC_2BPPV1_IMG;
        } else
          return null;
      if (n === Sl || n === bl || n === El)
        if (r = t.get("WEBGL_compressed_texture_etc"), r !== null) {
          if (n === Sl || n === bl)
            return a === ae ? r.COMPRESSED_SRGB8_ETC2 : r.COMPRESSED_RGB8_ETC2;
          if (n === El)
            return a === ae ? r.COMPRESSED_SRGB8_ALPHA8_ETC2_EAC : r.COMPRESSED_RGBA8_ETC2_EAC;
        } else
          return null;
      if (n === Tl || n === Al || n === wl || n === Cl || n === Rl || n === Il || n === Pl || n === Ll || n === Dl || n === Ul || n === Nl || n === Fl || n === Ol || n === Bl)
        if (r = t.get("WEBGL_compressed_texture_astc"), r !== null) {
          if (n === Tl)
            return a === ae ? r.COMPRESSED_SRGB8_ALPHA8_ASTC_4x4_KHR : r.COMPRESSED_RGBA_ASTC_4x4_KHR;
          if (n === Al)
            return a === ae ? r.COMPRESSED_SRGB8_ALPHA8_ASTC_5x4_KHR : r.COMPRESSED_RGBA_ASTC_5x4_KHR;
          if (n === wl)
            return a === ae ? r.COMPRESSED_SRGB8_ALPHA8_ASTC_5x5_KHR : r.COMPRESSED_RGBA_ASTC_5x5_KHR;
          if (n === Cl)
            return a === ae ? r.COMPRESSED_SRGB8_ALPHA8_ASTC_6x5_KHR : r.COMPRESSED_RGBA_ASTC_6x5_KHR;
          if (n === Rl)
            return a === ae ? r.COMPRESSED_SRGB8_ALPHA8_ASTC_6x6_KHR : r.COMPRESSED_RGBA_ASTC_6x6_KHR;
          if (n === Il)
            return a === ae ? r.COMPRESSED_SRGB8_ALPHA8_ASTC_8x5_KHR : r.COMPRESSED_RGBA_ASTC_8x5_KHR;
          if (n === Pl)
            return a === ae ? r.COMPRESSED_SRGB8_ALPHA8_ASTC_8x6_KHR : r.COMPRESSED_RGBA_ASTC_8x6_KHR;
          if (n === Ll)
            return a === ae ? r.COMPRESSED_SRGB8_ALPHA8_ASTC_8x8_KHR : r.COMPRESSED_RGBA_ASTC_8x8_KHR;
          if (n === Dl)
            return a === ae ? r.COMPRESSED_SRGB8_ALPHA8_ASTC_10x5_KHR : r.COMPRESSED_RGBA_ASTC_10x5_KHR;
          if (n === Ul)
            return a === ae ? r.COMPRESSED_SRGB8_ALPHA8_ASTC_10x6_KHR : r.COMPRESSED_RGBA_ASTC_10x6_KHR;
          if (n === Nl)
            return a === ae ? r.COMPRESSED_SRGB8_ALPHA8_ASTC_10x8_KHR : r.COMPRESSED_RGBA_ASTC_10x8_KHR;
          if (n === Fl)
            return a === ae ? r.COMPRESSED_SRGB8_ALPHA8_ASTC_10x10_KHR : r.COMPRESSED_RGBA_ASTC_10x10_KHR;
          if (n === Ol)
            return a === ae ? r.COMPRESSED_SRGB8_ALPHA8_ASTC_12x10_KHR : r.COMPRESSED_RGBA_ASTC_12x10_KHR;
          if (n === Bl)
            return a === ae ? r.COMPRESSED_SRGB8_ALPHA8_ASTC_12x12_KHR : r.COMPRESSED_RGBA_ASTC_12x12_KHR;
        } else
          return null;
      if (n === Jr || n === zl || n === kl)
        if (r = t.get("EXT_texture_compression_bptc"), r !== null) {
          if (n === Jr)
            return a === ae ? r.COMPRESSED_SRGB_ALPHA_BPTC_UNORM_EXT : r.COMPRESSED_RGBA_BPTC_UNORM_EXT;
          if (n === zl)
            return r.COMPRESSED_RGB_BPTC_SIGNED_FLOAT_EXT;
          if (n === kl)
            return r.COMPRESSED_RGB_BPTC_UNSIGNED_FLOAT_EXT;
        } else
          return null;
      if (n === hu || n === Vl || n === Hl || n === Gl)
        if (r = t.get("EXT_texture_compression_rgtc"), r !== null) {
          if (n === Jr)
            return r.COMPRESSED_RED_RGTC1_EXT;
          if (n === Vl)
            return r.COMPRESSED_SIGNED_RED_RGTC1_EXT;
          if (n === Hl)
            return r.COMPRESSED_RED_GREEN_RGTC2_EXT;
          if (n === Gl)
            return r.COMPRESSED_SIGNED_RED_GREEN_RGTC2_EXT;
        } else
          return null;
      return n === Ns ? s34.UNSIGNED_INT_24_8 : s34[n] !== undefined ? s34[n] : null;
    }
    return { convert: e };
  }
  var Oy = `
void main() {

	gl_Position = vec4( position, 1.0 );

}`;
  var By = `
uniform sampler2DArray depthColor;
uniform float depthWidth;
uniform float depthHeight;

void main() {

	vec2 coord = vec2( gl_FragCoord.x / depthWidth, gl_FragCoord.y / depthHeight );

	if ( coord.x >= 1.0 ) {

		gl_FragDepth = texture( depthColor, vec3( coord.x - 1.0, coord.y, 1 ) ).r;

	} else {

		gl_FragDepth = texture( depthColor, vec3( coord.x, coord.y, 0 ) ).r;

	}

}`;
  var Du = class {
    constructor() {
      this.texture = null, this.mesh = null, this.depthNear = 0, this.depthFar = 0;
    }
    init(t, e, n) {
      if (this.texture === null) {
        let i = new ye, r = t.properties.get(i);
        r.__webglTexture = e.texture, (e.depthNear !== n.depthNear || e.depthFar !== n.depthFar) && (this.depthNear = e.depthNear, this.depthFar = e.depthFar), this.texture = i;
      }
    }
    getMesh(t) {
      if (this.texture !== null && this.mesh === null) {
        let e = t.cameras[0].viewport, n = new tn({ vertexShader: Oy, fragmentShader: By, uniforms: { depthColor: { value: this.texture }, depthWidth: { value: e.z }, depthHeight: { value: e.w } } });
        this.mesh = new _e(new Rs(20, 20), n);
      }
      return this.mesh;
    }
    reset() {
      this.texture = null, this.mesh = null;
    }
    getDepthTexture() {
      return this.texture;
    }
  };
  var Uu = class extends cn {
    constructor(t, e) {
      super();
      let n = this, i = null, r = 1, a = null, o = "local-floor", l = 1, c = null, h = null, u = null, d = null, f = null, m = null, _ = new Du, g = e.getContextAttributes(), p = null, y = null, v = [], x = [], R = new $, T = null, I = new Me;
      I.viewport = new te;
      let P = new Me;
      P.viewport = new te;
      let b = [I, P], M = new jo, L = null, B = null;
      this.cameraAutoUpdate = true, this.enabled = false, this.isPresenting = false, this.getController = function(q) {
        let rt = v[q];
        return rt === undefined && (rt = new bs, v[q] = rt), rt.getTargetRaySpace();
      }, this.getControllerGrip = function(q) {
        let rt = v[q];
        return rt === undefined && (rt = new bs, v[q] = rt), rt.getGripSpace();
      }, this.getHand = function(q) {
        let rt = v[q];
        return rt === undefined && (rt = new bs, v[q] = rt), rt.getHandSpace();
      };
      function O(q) {
        let rt = x.indexOf(q.inputSource);
        if (rt === -1)
          return;
        let Rt = v[rt];
        Rt !== undefined && (Rt.update(q.inputSource, q.frame, c || a), Rt.dispatchEvent({ type: q.type, data: q.inputSource }));
      }
      function V() {
        i.removeEventListener("select", O), i.removeEventListener("selectstart", O), i.removeEventListener("selectend", O), i.removeEventListener("squeeze", O), i.removeEventListener("squeezestart", O), i.removeEventListener("squeezeend", O), i.removeEventListener("end", V), i.removeEventListener("inputsourceschange", Z);
        for (let q = 0;q < v.length; q++) {
          let rt = x[q];
          rt !== null && (x[q] = null, v[q].disconnect(rt));
        }
        L = null, B = null, _.reset(), t.setRenderTarget(p), f = null, d = null, u = null, i = null, y = null, Kt.stop(), n.isPresenting = false, t.setPixelRatio(T), t.setSize(R.width, R.height, false), n.dispatchEvent({ type: "sessionend" });
      }
      this.setFramebufferScaleFactor = function(q) {
        r = q, n.isPresenting === true && console.warn("THREE.WebXRManager: Cannot change framebuffer scale while presenting.");
      }, this.setReferenceSpaceType = function(q) {
        o = q, n.isPresenting === true && console.warn("THREE.WebXRManager: Cannot change reference space type while presenting.");
      }, this.getReferenceSpace = function() {
        return c || a;
      }, this.setReferenceSpace = function(q) {
        c = q;
      }, this.getBaseLayer = function() {
        return d !== null ? d : f;
      }, this.getBinding = function() {
        return u;
      }, this.getFrame = function() {
        return m;
      }, this.getSession = function() {
        return i;
      }, this.setSession = async function(q) {
        if (i = q, i !== null) {
          if (p = t.getRenderTarget(), i.addEventListener("select", O), i.addEventListener("selectstart", O), i.addEventListener("selectend", O), i.addEventListener("squeeze", O), i.addEventListener("squeezestart", O), i.addEventListener("squeezeend", O), i.addEventListener("end", V), i.addEventListener("inputsourceschange", Z), g.xrCompatible !== true && await e.makeXRCompatible(), T = t.getPixelRatio(), t.getSize(R), typeof XRWebGLBinding < "u" && "createProjectionLayer" in XRWebGLBinding.prototype) {
            let Rt = null, pt = null, It = null;
            g.depth && (It = g.stencil ? e.DEPTH24_STENCIL8 : e.DEPTH_COMPONENT24, Rt = g.stencil ? Fs : _s, pt = g.stencil ? Ns : Zn);
            let Yt = { colorFormat: e.RGBA8, depthFormat: It, scaleFactor: r };
            u = new XRWebGLBinding(i, e), d = u.createProjectionLayer(Yt), i.updateRenderState({ layers: [d] }), t.setPixelRatio(1), t.setSize(d.textureWidth, d.textureHeight, false), y = new hn(d.textureWidth, d.textureHeight, { format: ke, type: xn, depthTexture: new xr(d.textureWidth, d.textureHeight, pt, undefined, undefined, undefined, undefined, undefined, undefined, Rt), stencilBuffer: g.stencil, colorSpace: t.outputColorSpace, samples: g.antialias ? 4 : 0, resolveDepthBuffer: d.ignoreDepthValues === false, resolveStencilBuffer: d.ignoreDepthValues === false });
          } else {
            let Rt = { antialias: g.antialias, alpha: true, depth: g.depth, stencil: g.stencil, framebufferScaleFactor: r };
            f = new XRWebGLLayer(i, e, Rt), i.updateRenderState({ baseLayer: f }), t.setPixelRatio(1), t.setSize(f.framebufferWidth, f.framebufferHeight, false), y = new hn(f.framebufferWidth, f.framebufferHeight, { format: ke, type: xn, colorSpace: t.outputColorSpace, stencilBuffer: g.stencil, resolveDepthBuffer: f.ignoreDepthValues === false, resolveStencilBuffer: f.ignoreDepthValues === false });
          }
          y.isXRRenderTarget = true, this.setFoveation(l), c = null, a = await i.requestReferenceSpace(o), Kt.setContext(i), Kt.start(), n.isPresenting = true, n.dispatchEvent({ type: "sessionstart" });
        }
      }, this.getEnvironmentBlendMode = function() {
        if (i !== null)
          return i.environmentBlendMode;
      }, this.getDepthTexture = function() {
        return _.getDepthTexture();
      };
      function Z(q) {
        for (let rt = 0;rt < q.removed.length; rt++) {
          let Rt = q.removed[rt], pt = x.indexOf(Rt);
          pt >= 0 && (x[pt] = null, v[pt].disconnect(Rt));
        }
        for (let rt = 0;rt < q.added.length; rt++) {
          let Rt = q.added[rt], pt = x.indexOf(Rt);
          if (pt === -1) {
            for (let Yt = 0;Yt < v.length; Yt++)
              if (Yt >= x.length) {
                x.push(Rt), pt = Yt;
                break;
              } else if (x[Yt] === null) {
                x[Yt] = Rt, pt = Yt;
                break;
              }
            if (pt === -1)
              break;
          }
          let It = v[pt];
          It && It.connect(Rt);
        }
      }
      let H = new w, et = new w;
      function G(q, rt, Rt) {
        H.setFromMatrixPosition(rt.matrixWorld), et.setFromMatrixPosition(Rt.matrixWorld);
        let pt = H.distanceTo(et), It = rt.projectionMatrix.elements, Yt = Rt.projectionMatrix.elements, Lt = It[14] / (It[10] - 1), ce = It[14] / (It[10] + 1), jt = (It[9] + 1) / It[5], Zt = (It[9] - 1) / It[5], A = (It[8] - 1) / It[0], at = (Yt[8] + 1) / Yt[0], j = Lt * A, ot = Lt * at, Y = pt / (-A + at), xt = Y * -A;
        if (rt.matrixWorld.decompose(q.position, q.quaternion, q.scale), q.translateX(xt), q.translateZ(Y), q.matrixWorld.compose(q.position, q.quaternion, q.scale), q.matrixWorldInverse.copy(q.matrixWorld).invert(), It[10] === -1)
          q.projectionMatrix.copy(rt.projectionMatrix), q.projectionMatrixInverse.copy(rt.projectionMatrixInverse);
        else {
          let nt = Lt + Y, vt = ce + Y, Vt = j - xt, C = ot + (pt - xt), S = jt * ce / vt * nt, F = Zt * ce / vt * nt;
          q.projectionMatrix.makePerspective(Vt, C, S, F, nt, vt), q.projectionMatrixInverse.copy(q.projectionMatrix).invert();
        }
      }
      function lt(q, rt) {
        rt === null ? q.matrixWorld.copy(q.matrix) : q.matrixWorld.multiplyMatrices(rt.matrixWorld, q.matrix), q.matrixWorldInverse.copy(q.matrixWorld).invert();
      }
      this.updateCamera = function(q) {
        if (i === null)
          return;
        let { near: rt, far: Rt } = q;
        _.texture !== null && (_.depthNear > 0 && (rt = _.depthNear), _.depthFar > 0 && (Rt = _.depthFar)), M.near = P.near = I.near = rt, M.far = P.far = I.far = Rt, (L !== M.near || B !== M.far) && (i.updateRenderState({ depthNear: M.near, depthFar: M.far }), L = M.near, B = M.far), I.layers.mask = q.layers.mask | 2, P.layers.mask = q.layers.mask | 4, M.layers.mask = I.layers.mask | P.layers.mask;
        let pt = q.parent, It = M.cameras;
        lt(M, pt);
        for (let Yt = 0;Yt < It.length; Yt++)
          lt(It[Yt], pt);
        It.length === 2 ? G(M, I, P) : M.projectionMatrix.copy(I.projectionMatrix), gt(q, M, pt);
      };
      function gt(q, rt, Rt) {
        Rt === null ? q.matrix.copy(rt.matrixWorld) : (q.matrix.copy(Rt.matrixWorld), q.matrix.invert(), q.matrix.multiply(rt.matrixWorld)), q.matrix.decompose(q.position, q.quaternion, q.scale), q.updateMatrixWorld(true), q.projectionMatrix.copy(rt.projectionMatrix), q.projectionMatrixInverse.copy(rt.projectionMatrixInverse), q.isPerspectiveCamera && (q.fov = Di * 2 * Math.atan(1 / q.projectionMatrix.elements[5]), q.zoom = 1);
      }
      this.getCamera = function() {
        return M;
      }, this.getFoveation = function() {
        if (!(d === null && f === null))
          return l;
      }, this.setFoveation = function(q) {
        l = q, d !== null && (d.fixedFoveation = q), f !== null && f.fixedFoveation !== undefined && (f.fixedFoveation = q);
      }, this.hasDepthSensing = function() {
        return _.texture !== null;
      }, this.getDepthSensingMesh = function() {
        return _.getMesh(M);
      };
      let bt = null;
      function Wt(q, rt) {
        if (h = rt.getViewerPose(c || a), m = rt, h !== null) {
          let Rt = h.views;
          f !== null && (t.setRenderTargetFramebuffer(y, f.framebuffer), t.setRenderTarget(y));
          let pt = false;
          Rt.length !== M.cameras.length && (M.cameras.length = 0, pt = true);
          for (let Lt = 0;Lt < Rt.length; Lt++) {
            let ce = Rt[Lt], jt = null;
            if (f !== null)
              jt = f.getViewport(ce);
            else {
              let A = u.getViewSubImage(d, ce);
              jt = A.viewport, Lt === 0 && (t.setRenderTargetTextures(y, A.colorTexture, A.depthStencilTexture), t.setRenderTarget(y));
            }
            let Zt = b[Lt];
            Zt === undefined && (Zt = new Me, Zt.layers.enable(Lt), Zt.viewport = new te, b[Lt] = Zt), Zt.matrix.fromArray(ce.transform.matrix), Zt.matrix.decompose(Zt.position, Zt.quaternion, Zt.scale), Zt.projectionMatrix.fromArray(ce.projectionMatrix), Zt.projectionMatrixInverse.copy(Zt.projectionMatrix).invert(), Zt.viewport.set(jt.x, jt.y, jt.width, jt.height), Lt === 0 && (M.matrix.copy(Zt.matrix), M.matrix.decompose(M.position, M.quaternion, M.scale)), pt === true && M.cameras.push(Zt);
          }
          let It = i.enabledFeatures;
          if (It && It.includes("depth-sensing") && i.depthUsage == "gpu-optimized" && u) {
            let Lt = u.getDepthInformation(Rt[0]);
            Lt && Lt.isValid && Lt.texture && _.init(t, Lt, i.renderState);
          }
        }
        for (let Rt = 0;Rt < v.length; Rt++) {
          let pt = x[Rt], It = v[Rt];
          pt !== null && It !== undefined && It.update(pt, rt, c || a);
        }
        bt && bt(q, rt), rt.detectedPlanes && n.dispatchEvent({ type: "planesdetected", data: rt }), m = null;
      }
      let Kt = new wp;
      Kt.setAnimationLoop(Wt), this.setAnimationLoop = function(q) {
        bt = q;
      }, this.dispose = function() {};
    }
  };
  var Yi = new je;
  var zy = new Ft;
  function ky(s34, t) {
    function e(g, p) {
      g.matrixAutoUpdate === true && g.updateMatrix(), p.value.copy(g.matrix);
    }
    function n(g, p) {
      p.color.getRGB(g.fogColor.value, gu(s34)), p.isFog ? (g.fogNear.value = p.near, g.fogFar.value = p.far) : p.isFogExp2 && (g.fogDensity.value = p.density);
    }
    function i(g, p, y, v, x) {
      p.isMeshBasicMaterial || p.isMeshLambertMaterial ? r(g, p) : p.isMeshToonMaterial ? (r(g, p), u(g, p)) : p.isMeshPhongMaterial ? (r(g, p), h(g, p)) : p.isMeshStandardMaterial ? (r(g, p), d(g, p), p.isMeshPhysicalMaterial && f(g, p, x)) : p.isMeshMatcapMaterial ? (r(g, p), m(g, p)) : p.isMeshDepthMaterial ? r(g, p) : p.isMeshDistanceMaterial ? (r(g, p), _(g, p)) : p.isMeshNormalMaterial ? r(g, p) : p.isLineBasicMaterial ? (a(g, p), p.isLineDashedMaterial && o(g, p)) : p.isPointsMaterial ? l(g, p, y, v) : p.isSpriteMaterial ? c(g, p) : p.isShadowMaterial ? (g.color.value.copy(p.color), g.opacity.value = p.opacity) : p.isShaderMaterial && (p.uniformsNeedUpdate = false);
    }
    function r(g, p) {
      g.opacity.value = p.opacity, p.color && g.diffuse.value.copy(p.color), p.emissive && g.emissive.value.copy(p.emissive).multiplyScalar(p.emissiveIntensity), p.map && (g.map.value = p.map, e(p.map, g.mapTransform)), p.alphaMap && (g.alphaMap.value = p.alphaMap, e(p.alphaMap, g.alphaMapTransform)), p.bumpMap && (g.bumpMap.value = p.bumpMap, e(p.bumpMap, g.bumpMapTransform), g.bumpScale.value = p.bumpScale, p.side === Ve && (g.bumpScale.value *= -1)), p.normalMap && (g.normalMap.value = p.normalMap, e(p.normalMap, g.normalMapTransform), g.normalScale.value.copy(p.normalScale), p.side === Ve && g.normalScale.value.negate()), p.displacementMap && (g.displacementMap.value = p.displacementMap, e(p.displacementMap, g.displacementMapTransform), g.displacementScale.value = p.displacementScale, g.displacementBias.value = p.displacementBias), p.emissiveMap && (g.emissiveMap.value = p.emissiveMap, e(p.emissiveMap, g.emissiveMapTransform)), p.specularMap && (g.specularMap.value = p.specularMap, e(p.specularMap, g.specularMapTransform)), p.alphaTest > 0 && (g.alphaTest.value = p.alphaTest);
      let y = t.get(p), v = y.envMap, x = y.envMapRotation;
      v && (g.envMap.value = v, Yi.copy(x), Yi.x *= -1, Yi.y *= -1, Yi.z *= -1, v.isCubeTexture && v.isRenderTargetTexture === false && (Yi.y *= -1, Yi.z *= -1), g.envMapRotation.value.setFromMatrix4(zy.makeRotationFromEuler(Yi)), g.flipEnvMap.value = v.isCubeTexture && v.isRenderTargetTexture === false ? -1 : 1, g.reflectivity.value = p.reflectivity, g.ior.value = p.ior, g.refractionRatio.value = p.refractionRatio), p.lightMap && (g.lightMap.value = p.lightMap, g.lightMapIntensity.value = p.lightMapIntensity, e(p.lightMap, g.lightMapTransform)), p.aoMap && (g.aoMap.value = p.aoMap, g.aoMapIntensity.value = p.aoMapIntensity, e(p.aoMap, g.aoMapTransform));
    }
    function a(g, p) {
      g.diffuse.value.copy(p.color), g.opacity.value = p.opacity, p.map && (g.map.value = p.map, e(p.map, g.mapTransform));
    }
    function o(g, p) {
      g.dashSize.value = p.dashSize, g.totalSize.value = p.dashSize + p.gapSize, g.scale.value = p.scale;
    }
    function l(g, p, y, v) {
      g.diffuse.value.copy(p.color), g.opacity.value = p.opacity, g.size.value = p.size * y, g.scale.value = v * 0.5, p.map && (g.map.value = p.map, e(p.map, g.uvTransform)), p.alphaMap && (g.alphaMap.value = p.alphaMap, e(p.alphaMap, g.alphaMapTransform)), p.alphaTest > 0 && (g.alphaTest.value = p.alphaTest);
    }
    function c(g, p) {
      g.diffuse.value.copy(p.color), g.opacity.value = p.opacity, g.rotation.value = p.rotation, p.map && (g.map.value = p.map, e(p.map, g.mapTransform)), p.alphaMap && (g.alphaMap.value = p.alphaMap, e(p.alphaMap, g.alphaMapTransform)), p.alphaTest > 0 && (g.alphaTest.value = p.alphaTest);
    }
    function h(g, p) {
      g.specular.value.copy(p.specular), g.shininess.value = Math.max(p.shininess, 0.0001);
    }
    function u(g, p) {
      p.gradientMap && (g.gradientMap.value = p.gradientMap);
    }
    function d(g, p) {
      g.metalness.value = p.metalness, p.metalnessMap && (g.metalnessMap.value = p.metalnessMap, e(p.metalnessMap, g.metalnessMapTransform)), g.roughness.value = p.roughness, p.roughnessMap && (g.roughnessMap.value = p.roughnessMap, e(p.roughnessMap, g.roughnessMapTransform)), p.envMap && (g.envMapIntensity.value = p.envMapIntensity);
    }
    function f(g, p, y) {
      g.ior.value = p.ior, p.sheen > 0 && (g.sheenColor.value.copy(p.sheenColor).multiplyScalar(p.sheen), g.sheenRoughness.value = p.sheenRoughness, p.sheenColorMap && (g.sheenColorMap.value = p.sheenColorMap, e(p.sheenColorMap, g.sheenColorMapTransform)), p.sheenRoughnessMap && (g.sheenRoughnessMap.value = p.sheenRoughnessMap, e(p.sheenRoughnessMap, g.sheenRoughnessMapTransform))), p.clearcoat > 0 && (g.clearcoat.value = p.clearcoat, g.clearcoatRoughness.value = p.clearcoatRoughness, p.clearcoatMap && (g.clearcoatMap.value = p.clearcoatMap, e(p.clearcoatMap, g.clearcoatMapTransform)), p.clearcoatRoughnessMap && (g.clearcoatRoughnessMap.value = p.clearcoatRoughnessMap, e(p.clearcoatRoughnessMap, g.clearcoatRoughnessMapTransform)), p.clearcoatNormalMap && (g.clearcoatNormalMap.value = p.clearcoatNormalMap, e(p.clearcoatNormalMap, g.clearcoatNormalMapTransform), g.clearcoatNormalScale.value.copy(p.clearcoatNormalScale), p.side === Ve && g.clearcoatNormalScale.value.negate())), p.dispersion > 0 && (g.dispersion.value = p.dispersion), p.iridescence > 0 && (g.iridescence.value = p.iridescence, g.iridescenceIOR.value = p.iridescenceIOR, g.iridescenceThicknessMinimum.value = p.iridescenceThicknessRange[0], g.iridescenceThicknessMaximum.value = p.iridescenceThicknessRange[1], p.iridescenceMap && (g.iridescenceMap.value = p.iridescenceMap, e(p.iridescenceMap, g.iridescenceMapTransform)), p.iridescenceThicknessMap && (g.iridescenceThicknessMap.value = p.iridescenceThicknessMap, e(p.iridescenceThicknessMap, g.iridescenceThicknessMapTransform))), p.transmission > 0 && (g.transmission.value = p.transmission, g.transmissionSamplerMap.value = y.texture, g.transmissionSamplerSize.value.set(y.width, y.height), p.transmissionMap && (g.transmissionMap.value = p.transmissionMap, e(p.transmissionMap, g.transmissionMapTransform)), g.thickness.value = p.thickness, p.thicknessMap && (g.thicknessMap.value = p.thicknessMap, e(p.thicknessMap, g.thicknessMapTransform)), g.attenuationDistance.value = p.attenuationDistance, g.attenuationColor.value.copy(p.attenuationColor)), p.anisotropy > 0 && (g.anisotropyVector.value.set(p.anisotropy * Math.cos(p.anisotropyRotation), p.anisotropy * Math.sin(p.anisotropyRotation)), p.anisotropyMap && (g.anisotropyMap.value = p.anisotropyMap, e(p.anisotropyMap, g.anisotropyMapTransform))), g.specularIntensity.value = p.specularIntensity, g.specularColor.value.copy(p.specularColor), p.specularColorMap && (g.specularColorMap.value = p.specularColorMap, e(p.specularColorMap, g.specularColorMapTransform)), p.specularIntensityMap && (g.specularIntensityMap.value = p.specularIntensityMap, e(p.specularIntensityMap, g.specularIntensityMapTransform));
    }
    function m(g, p) {
      p.matcap && (g.matcap.value = p.matcap);
    }
    function _(g, p) {
      let y = t.get(p).light;
      g.referencePosition.value.setFromMatrixPosition(y.matrixWorld), g.nearDistance.value = y.shadow.camera.near, g.farDistance.value = y.shadow.camera.far;
    }
    return { refreshFogUniforms: n, refreshMaterialUniforms: i };
  }
  function Vy(s34, t, e, n) {
    let i = {}, r = {}, a = [], o = s34.getParameter(s34.MAX_UNIFORM_BUFFER_BINDINGS);
    function l(y, v) {
      let x = v.program;
      n.uniformBlockBinding(y, x);
    }
    function c(y, v) {
      let x = i[y.id];
      x === undefined && (m(y), x = h(y), i[y.id] = x, y.addEventListener("dispose", g));
      let R = v.program;
      n.updateUBOMapping(y, R);
      let T = t.render.frame;
      r[y.id] !== T && (d(y), r[y.id] = T);
    }
    function h(y) {
      let v = u();
      y.__bindingPointIndex = v;
      let x = s34.createBuffer(), R = y.__size, T = y.usage;
      return s34.bindBuffer(s34.UNIFORM_BUFFER, x), s34.bufferData(s34.UNIFORM_BUFFER, R, T), s34.bindBuffer(s34.UNIFORM_BUFFER, null), s34.bindBufferBase(s34.UNIFORM_BUFFER, v, x), x;
    }
    function u() {
      for (let y = 0;y < o; y++)
        if (a.indexOf(y) === -1)
          return a.push(y), y;
      return console.error("THREE.WebGLRenderer: Maximum number of simultaneously usable uniforms groups reached."), 0;
    }
    function d(y) {
      let v = i[y.id], x = y.uniforms, R = y.__cache;
      s34.bindBuffer(s34.UNIFORM_BUFFER, v);
      for (let T = 0, I = x.length;T < I; T++) {
        let P = Array.isArray(x[T]) ? x[T] : [x[T]];
        for (let b = 0, M = P.length;b < M; b++) {
          let L = P[b];
          if (f(L, T, b, R) === true) {
            let B = L.__offset, O = Array.isArray(L.value) ? L.value : [L.value], V = 0;
            for (let Z = 0;Z < O.length; Z++) {
              let H = O[Z], et = _(H);
              typeof H == "number" || typeof H == "boolean" ? (L.__data[0] = H, s34.bufferSubData(s34.UNIFORM_BUFFER, B + V, L.__data)) : H.isMatrix3 ? (L.__data[0] = H.elements[0], L.__data[1] = H.elements[1], L.__data[2] = H.elements[2], L.__data[3] = 0, L.__data[4] = H.elements[3], L.__data[5] = H.elements[4], L.__data[6] = H.elements[5], L.__data[7] = 0, L.__data[8] = H.elements[6], L.__data[9] = H.elements[7], L.__data[10] = H.elements[8], L.__data[11] = 0) : (H.toArray(L.__data, V), V += et.storage / Float32Array.BYTES_PER_ELEMENT);
            }
            s34.bufferSubData(s34.UNIFORM_BUFFER, B, L.__data);
          }
        }
      }
      s34.bindBuffer(s34.UNIFORM_BUFFER, null);
    }
    function f(y, v, x, R) {
      let T = y.value, I = v + "_" + x;
      if (R[I] === undefined)
        return typeof T == "number" || typeof T == "boolean" ? R[I] = T : R[I] = T.clone(), true;
      {
        let P = R[I];
        if (typeof T == "number" || typeof T == "boolean") {
          if (P !== T)
            return R[I] = T, true;
        } else if (P.equals(T) === false)
          return P.copy(T), true;
      }
      return false;
    }
    function m(y) {
      let v = y.uniforms, x = 0, R = 16;
      for (let I = 0, P = v.length;I < P; I++) {
        let b = Array.isArray(v[I]) ? v[I] : [v[I]];
        for (let M = 0, L = b.length;M < L; M++) {
          let B = b[M], O = Array.isArray(B.value) ? B.value : [B.value];
          for (let V = 0, Z = O.length;V < Z; V++) {
            let H = O[V], et = _(H), G = x % R, lt = G % et.boundary, gt = G + lt;
            x += lt, gt !== 0 && R - gt < et.storage && (x += R - gt), B.__data = new Float32Array(et.storage / Float32Array.BYTES_PER_ELEMENT), B.__offset = x, x += et.storage;
          }
        }
      }
      let T = x % R;
      return T > 0 && (x += R - T), y.__size = x, y.__cache = {}, this;
    }
    function _(y) {
      let v = { boundary: 0, storage: 0 };
      return typeof y == "number" || typeof y == "boolean" ? (v.boundary = 4, v.storage = 4) : y.isVector2 ? (v.boundary = 8, v.storage = 8) : y.isVector3 || y.isColor ? (v.boundary = 16, v.storage = 12) : y.isVector4 ? (v.boundary = 16, v.storage = 16) : y.isMatrix3 ? (v.boundary = 48, v.storage = 48) : y.isMatrix4 ? (v.boundary = 64, v.storage = 64) : y.isTexture ? console.warn("THREE.WebGLRenderer: Texture samplers can not be part of an uniforms group.") : console.warn("THREE.WebGLRenderer: Unsupported uniform value type.", y), v;
    }
    function g(y) {
      let v = y.target;
      v.removeEventListener("dispose", g);
      let x = a.indexOf(v.__bindingPointIndex);
      a.splice(x, 1), s34.deleteBuffer(i[v.id]), delete i[v.id], delete r[v.id];
    }
    function p() {
      for (let y in i)
        s34.deleteBuffer(i[y]);
      a = [], i = {}, r = {};
    }
    return { bind: l, update: c, dispose: p };
  }
  var Ap = class {
    constructor(t = {}) {
      let { canvas: e = Hf(), context: n = null, depth: i = true, stencil: r = false, alpha: a = false, antialias: o = false, premultipliedAlpha: l = true, preserveDrawingBuffer: c = false, powerPreference: h = "default", failIfMajorPerformanceCaveat: u = false, reverseDepthBuffer: d = false } = t;
      this.isWebGLRenderer = true;
      let f;
      if (n !== null) {
        if (typeof WebGLRenderingContext < "u" && n instanceof WebGLRenderingContext)
          throw new Error("THREE.WebGLRenderer: WebGL 1 is not supported since r163.");
        f = n.getContextAttributes().alpha;
      } else
        f = a;
      let m = new Uint32Array(4), _ = new Int32Array(4), g = null, p = null, y = [], v = [];
      this.domElement = e, this.debug = { checkShaderErrors: true, onShaderError: null }, this.autoClear = true, this.autoClearColor = true, this.autoClearDepth = true, this.autoClearStencil = true, this.sortObjects = true, this.clippingPlanes = [], this.localClippingEnabled = false, this.toneMapping = qn, this.toneMappingExposure = 1, this.transmissionResolutionScale = 1;
      let x = this, R = false;
      this._outputColorSpace = Xe;
      let T = 0, I = 0, P = null, b = -1, M = null, L = new te, B = new te, O = null, V = new mt(0), Z = 0, H = e.width, et = e.height, G = 1, lt = null, gt = null, bt = new te(0, 0, H, et), Wt = new te(0, 0, H, et), Kt = false, q = new oi, rt = false, Rt = false, pt = new Ft, It = new Ft, Yt = new w, Lt = new te, ce = { background: null, fog: null, environment: null, overrideMaterial: null, isScene: true }, jt = false;
      function Zt() {
        return P === null ? G : 1;
      }
      let A = n;
      function at(E, U) {
        return e.getContext(E, U);
      }
      try {
        let E = { alpha: true, depth: i, stencil: r, antialias: o, premultipliedAlpha: l, preserveDrawingBuffer: c, powerPreference: h, failIfMajorPerformanceCaveat: u };
        if ("setAttribute" in e && e.setAttribute("data-engine", `three.js r${"178"}`), e.addEventListener("webglcontextlost", St, false), e.addEventListener("webglcontextrestored", it, false), e.addEventListener("webglcontextcreationerror", J, false), A === null) {
          let U = "webgl2";
          if (A = at(U, E), A === null)
            throw at(U) ? new Error("Error creating WebGL context with your selected attributes.") : new Error("Error creating WebGL context.");
        }
      } catch (E) {
        throw console.error("THREE.WebGLRenderer: " + E.message), E;
      }
      let j, ot, Y, xt, nt, vt, Vt, C, S, F, W, K, X, wt, ct, Et, Ct, Q, yt, Nt, Ut, ht, zt, D;
      function dt() {
        j = new rv(A), j.init(), ht = new Fy(A, j), ot = new Q0(A, j, t, ht), Y = new Uy(A, j), ot.reverseDepthBuffer && d && Y.buffers.depth.setReversed(true), xt = new lv(A), nt = new My, vt = new Ny(A, j, Y, nt, ot, ht, xt), Vt = new tv(x), C = new sv(x), S = new p_(A), zt = new $0(A, S), F = new av(A, S, xt, zt), W = new hv(A, F, S, xt), yt = new cv(A, ot, vt), Et = new j0(nt), K = new yy(x, Vt, C, j, ot, zt, Et), X = new ky(x, nt), wt = new by, ct = new Ry(j), Q = new J0(x, Vt, C, Y, W, f, l), Ct = new Ly(x, W, ot), D = new Vy(A, xt, ot, Y), Nt = new K0(A, j, xt), Ut = new ov(A, j, xt), xt.programs = K.programs, x.capabilities = ot, x.extensions = j, x.properties = nt, x.renderLists = wt, x.shadowMap = Ct, x.state = Y, x.info = xt;
      }
      dt();
      let tt = new Uu(x, A);
      this.xr = tt, this.getContext = function() {
        return A;
      }, this.getContextAttributes = function() {
        return A.getContextAttributes();
      }, this.forceContextLoss = function() {
        let E = j.get("WEBGL_lose_context");
        E && E.loseContext();
      }, this.forceContextRestore = function() {
        let E = j.get("WEBGL_lose_context");
        E && E.restoreContext();
      }, this.getPixelRatio = function() {
        return G;
      }, this.setPixelRatio = function(E) {
        E !== undefined && (G = E, this.setSize(H, et, false));
      }, this.getSize = function(E) {
        return E.set(H, et);
      }, this.setSize = function(E, U, z = true) {
        if (tt.isPresenting) {
          console.warn("THREE.WebGLRenderer: Can't change size while VR device is presenting.");
          return;
        }
        H = E, et = U, e.width = Math.floor(E * G), e.height = Math.floor(U * G), z === true && (e.style.width = E + "px", e.style.height = U + "px"), this.setViewport(0, 0, E, U);
      }, this.getDrawingBufferSize = function(E) {
        return E.set(H * G, et * G).floor();
      }, this.setDrawingBufferSize = function(E, U, z) {
        H = E, et = U, G = z, e.width = Math.floor(E * z), e.height = Math.floor(U * z), this.setViewport(0, 0, E, U);
      }, this.getCurrentViewport = function(E) {
        return E.copy(L);
      }, this.getViewport = function(E) {
        return E.copy(bt);
      }, this.setViewport = function(E, U, z, k) {
        E.isVector4 ? bt.set(E.x, E.y, E.z, E.w) : bt.set(E, U, z, k), Y.viewport(L.copy(bt).multiplyScalar(G).round());
      }, this.getScissor = function(E) {
        return E.copy(Wt);
      }, this.setScissor = function(E, U, z, k) {
        E.isVector4 ? Wt.set(E.x, E.y, E.z, E.w) : Wt.set(E, U, z, k), Y.scissor(B.copy(Wt).multiplyScalar(G).round());
      }, this.getScissorTest = function() {
        return Kt;
      }, this.setScissorTest = function(E) {
        Y.setScissorTest(Kt = E);
      }, this.setOpaqueSort = function(E) {
        lt = E;
      }, this.setTransparentSort = function(E) {
        gt = E;
      }, this.getClearColor = function(E) {
        return E.copy(Q.getClearColor());
      }, this.setClearColor = function() {
        Q.setClearColor(...arguments);
      }, this.getClearAlpha = function() {
        return Q.getClearAlpha();
      }, this.setClearAlpha = function() {
        Q.setClearAlpha(...arguments);
      }, this.clear = function(E = true, U = true, z = true) {
        let k = 0;
        if (E) {
          let N = false;
          if (P !== null) {
            let st = P.texture.format;
            N = st === _l || st === gl || st === Wr;
          }
          if (N) {
            let st = P.texture.type, ft = st === xn || st === Zn || st === Ds || st === Ns || st === fl || st === pl, At = Q.getClearColor(), Mt = Q.getClearAlpha(), Ot = At.r, Bt = At.g, Pt = At.b;
            ft ? (m[0] = Ot, m[1] = Bt, m[2] = Pt, m[3] = Mt, A.clearBufferuiv(A.COLOR, 0, m)) : (_[0] = Ot, _[1] = Bt, _[2] = Pt, _[3] = Mt, A.clearBufferiv(A.COLOR, 0, _));
          } else
            k |= A.COLOR_BUFFER_BIT;
        }
        U && (k |= A.DEPTH_BUFFER_BIT), z && (k |= A.STENCIL_BUFFER_BIT, this.state.buffers.stencil.setMask(4294967295)), A.clear(k);
      }, this.clearColor = function() {
        this.clear(true, false, false);
      }, this.clearDepth = function() {
        this.clear(false, true, false);
      }, this.clearStencil = function() {
        this.clear(false, false, true);
      }, this.dispose = function() {
        e.removeEventListener("webglcontextlost", St, false), e.removeEventListener("webglcontextrestored", it, false), e.removeEventListener("webglcontextcreationerror", J, false), Q.dispose(), wt.dispose(), ct.dispose(), nt.dispose(), Vt.dispose(), C.dispose(), W.dispose(), zt.dispose(), D.dispose(), K.dispose(), tt.dispose(), tt.removeEventListener("sessionstart", Fu), tt.removeEventListener("sessionend", Ou), ui.stop();
      };
      function St(E) {
        E.preventDefault(), console.log("THREE.WebGLRenderer: Context Lost."), R = true;
      }
      function it() {
        console.log("THREE.WebGLRenderer: Context Restored."), R = false;
        let E = xt.autoReset, U = Ct.enabled, z = Ct.autoUpdate, k = Ct.needsUpdate, N = Ct.type;
        dt(), xt.autoReset = E, Ct.enabled = U, Ct.autoUpdate = z, Ct.needsUpdate = k, Ct.type = N;
      }
      function J(E) {
        console.error("THREE.WebGLRenderer: A WebGL context could not be created. Reason: ", E.statusMessage);
      }
      function Tt(E) {
        let U = E.target;
        U.removeEventListener("dispose", Tt), Ht(U);
      }
      function Ht(E) {
        he(E), nt.remove(E);
      }
      function he(E) {
        let U = nt.get(E).programs;
        U !== undefined && (U.forEach(function(z) {
          K.releaseProgram(z);
        }), E.isShaderMaterial && K.releaseShaderCache(E));
      }
      this.renderBufferDirect = function(E, U, z, k, N, st) {
        U === null && (U = ce);
        let ft = N.isMesh && N.matrixWorld.determinant() < 0, At = Lp(E, U, z, k, N);
        Y.setMaterial(k, ft);
        let Mt = z.index, Ot = 1;
        if (k.wireframe === true) {
          if (Mt = F.getWireframeAttribute(z), Mt === undefined)
            return;
          Ot = 2;
        }
        let Bt = z.drawRange, Pt = z.attributes.position, $t = Bt.start * Ot, oe = (Bt.start + Bt.count) * Ot;
        st !== null && ($t = Math.max($t, st.start * Ot), oe = Math.min(oe, (st.start + st.count) * Ot)), Mt !== null ? ($t = Math.max($t, 0), oe = Math.min(oe, Mt.count)) : Pt != null && ($t = Math.max($t, 0), oe = Math.min(oe, Pt.count));
        let me = oe - $t;
        if (me < 0 || me === 1 / 0)
          return;
        zt.setup(N, k, At, z, Mt);
        let ue, le = Nt;
        if (Mt !== null && (ue = S.get(Mt), le = Ut, le.setIndex(ue)), N.isMesh)
          k.wireframe === true ? (Y.setLineWidth(k.wireframeLinewidth * Zt()), le.setMode(A.LINES)) : le.setMode(A.TRIANGLES);
        else if (N.isLine) {
          let Dt = k.linewidth;
          Dt === undefined && (Dt = 1), Y.setLineWidth(Dt * Zt()), N.isLineSegments ? le.setMode(A.LINES) : N.isLineLoop ? le.setMode(A.LINE_LOOP) : le.setMode(A.LINE_STRIP);
        } else
          N.isPoints ? le.setMode(A.POINTS) : N.isSprite && le.setMode(A.TRIANGLES);
        if (N.isBatchedMesh)
          if (N._multiDrawInstances !== null)
            Ui("THREE.WebGLRenderer: renderMultiDrawInstances has been deprecated and will be removed in r184. Append to renderMultiDraw arguments and use indirection."), le.renderMultiDrawInstances(N._multiDrawStarts, N._multiDrawCounts, N._multiDrawCount, N._multiDrawInstances);
          else if (j.get("WEBGL_multi_draw"))
            le.renderMultiDraw(N._multiDrawStarts, N._multiDrawCounts, N._multiDrawCount);
          else {
            let { _multiDrawStarts: Dt, _multiDrawCounts: fe, _multiDrawCount: ee } = N, Ze = Mt ? S.get(Mt).bytesPerElement : 1, $i = nt.get(k).currentProgram.getUniforms();
            for (let Je = 0;Je < ee; Je++)
              $i.setValue(A, "_gl_DrawID", Je), le.render(Dt[Je] / Ze, fe[Je]);
          }
        else if (N.isInstancedMesh)
          le.renderInstances($t, me, N.count);
        else if (z.isInstancedBufferGeometry) {
          let Dt = z._maxInstanceCount !== undefined ? z._maxInstanceCount : 1 / 0, fe = Math.min(z.instanceCount, Dt);
          le.renderInstances($t, me, fe);
        } else
          le.render($t, me);
      };
      function se(E, U, z) {
        E.transparent === true && E.side === Rn && E.forceSinglePass === false ? (E.side = Ve, E.needsUpdate = true, Qr(E, U, z), E.side = Hn, E.needsUpdate = true, Qr(E, U, z), E.side = Rn) : Qr(E, U, z);
      }
      this.compile = function(E, U, z = null) {
        z === null && (z = E), p = ct.get(z), p.init(U), v.push(p), z.traverseVisible(function(N) {
          N.isLight && N.layers.test(U.layers) && (p.pushLight(N), N.castShadow && p.pushShadow(N));
        }), E !== z && E.traverseVisible(function(N) {
          N.isLight && N.layers.test(U.layers) && (p.pushLight(N), N.castShadow && p.pushShadow(N));
        }), p.setupLights();
        let k = new Set;
        return E.traverse(function(N) {
          if (!(N.isMesh || N.isPoints || N.isLine || N.isSprite))
            return;
          let st = N.material;
          if (st)
            if (Array.isArray(st))
              for (let ft = 0;ft < st.length; ft++) {
                let At = st[ft];
                se(At, z, N), k.add(At);
              }
            else
              se(st, z, N), k.add(st);
        }), p = v.pop(), k;
      }, this.compileAsync = function(E, U, z = null) {
        let k = this.compile(E, U, z);
        return new Promise((N) => {
          function st() {
            if (k.forEach(function(ft) {
              nt.get(ft).currentProgram.isReady() && k.delete(ft);
            }), k.size === 0) {
              N(E);
              return;
            }
            setTimeout(st, 10);
          }
          j.get("KHR_parallel_shader_compile") !== null ? st() : setTimeout(st, 10);
        });
      };
      let dn = null;
      function Ln(E) {
        dn && dn(E);
      }
      function Fu() {
        ui.stop();
      }
      function Ou() {
        ui.start();
      }
      let ui = new wp;
      ui.setAnimationLoop(Ln), typeof self < "u" && ui.setContext(self), this.setAnimationLoop = function(E) {
        dn = E, tt.setAnimationLoop(E), E === null ? ui.stop() : ui.start();
      }, tt.addEventListener("sessionstart", Fu), tt.addEventListener("sessionend", Ou), this.render = function(E, U) {
        if (U !== undefined && U.isCamera !== true) {
          console.error("THREE.WebGLRenderer.render: camera is not an instance of THREE.Camera.");
          return;
        }
        if (R === true)
          return;
        if (E.matrixWorldAutoUpdate === true && E.updateMatrixWorld(), U.parent === null && U.matrixWorldAutoUpdate === true && U.updateMatrixWorld(), tt.enabled === true && tt.isPresenting === true && (tt.cameraAutoUpdate === true && tt.updateCamera(U), U = tt.getCamera()), E.isScene === true && E.onBeforeRender(x, E, U, P), p = ct.get(E, v.length), p.init(U), v.push(p), It.multiplyMatrices(U.projectionMatrix, U.matrixWorldInverse), q.setFromProjectionMatrix(It), Rt = this.localClippingEnabled, rt = Et.init(this.clippingPlanes, Rt), g = wt.get(E, y.length), g.init(), y.push(g), tt.enabled === true && tt.isPresenting === true) {
          let st = x.xr.getDepthSensingMesh();
          st !== null && Kl(st, U, -1 / 0, x.sortObjects);
        }
        Kl(E, U, 0, x.sortObjects), g.finish(), x.sortObjects === true && g.sort(lt, gt), jt = tt.enabled === false || tt.isPresenting === false || tt.hasDepthSensing() === false, jt && Q.addToRenderList(g, E), this.info.render.frame++, rt === true && Et.beginShadows();
        let z = p.state.shadowsArray;
        Ct.render(z, E, U), rt === true && Et.endShadows(), this.info.autoReset === true && this.info.reset();
        let { opaque: k, transmissive: N } = g;
        if (p.setupLights(), U.isArrayCamera) {
          let st = U.cameras;
          if (N.length > 0)
            for (let ft = 0, At = st.length;ft < At; ft++) {
              let Mt = st[ft];
              zu(k, N, E, Mt);
            }
          jt && Q.render(E);
          for (let ft = 0, At = st.length;ft < At; ft++) {
            let Mt = st[ft];
            Bu(g, E, Mt, Mt.viewport);
          }
        } else
          N.length > 0 && zu(k, N, E, U), jt && Q.render(E), Bu(g, E, U);
        P !== null && I === 0 && (vt.updateMultisampleRenderTarget(P), vt.updateRenderTargetMipmap(P)), E.isScene === true && E.onAfterRender(x, E, U), zt.resetDefaultState(), b = -1, M = null, v.pop(), v.length > 0 ? (p = v[v.length - 1], rt === true && Et.setGlobalState(x.clippingPlanes, p.state.camera)) : p = null, y.pop(), y.length > 0 ? g = y[y.length - 1] : g = null;
      };
      function Kl(E, U, z, k) {
        if (E.visible === false)
          return;
        if (E.layers.test(U.layers)) {
          if (E.isGroup)
            z = E.renderOrder;
          else if (E.isLOD)
            E.autoUpdate === true && E.update(U);
          else if (E.isLight)
            p.pushLight(E), E.castShadow && p.pushShadow(E);
          else if (E.isSprite) {
            if (!E.frustumCulled || q.intersectsSprite(E)) {
              k && Lt.setFromMatrixPosition(E.matrixWorld).applyMatrix4(It);
              let ft = W.update(E), At = E.material;
              At.visible && g.push(E, ft, At, z, Lt.z, null);
            }
          } else if ((E.isMesh || E.isLine || E.isPoints) && (!E.frustumCulled || q.intersectsObject(E))) {
            let ft = W.update(E), At = E.material;
            if (k && (E.boundingSphere !== undefined ? (E.boundingSphere === null && E.computeBoundingSphere(), Lt.copy(E.boundingSphere.center)) : (ft.boundingSphere === null && ft.computeBoundingSphere(), Lt.copy(ft.boundingSphere.center)), Lt.applyMatrix4(E.matrixWorld).applyMatrix4(It)), Array.isArray(At)) {
              let Mt = ft.groups;
              for (let Ot = 0, Bt = Mt.length;Ot < Bt; Ot++) {
                let Pt = Mt[Ot], $t = At[Pt.materialIndex];
                $t && $t.visible && g.push(E, ft, $t, z, Lt.z, Pt);
              }
            } else
              At.visible && g.push(E, ft, At, z, Lt.z, null);
          }
        }
        let st = E.children;
        for (let ft = 0, At = st.length;ft < At; ft++)
          Kl(st[ft], U, z, k);
      }
      function Bu(E, U, z, k) {
        let { opaque: N, transmissive: st, transparent: ft } = E;
        p.setupLightsView(z), rt === true && Et.setGlobalState(x.clippingPlanes, z), k && Y.viewport(L.copy(k)), N.length > 0 && Kr(N, U, z), st.length > 0 && Kr(st, U, z), ft.length > 0 && Kr(ft, U, z), Y.buffers.depth.setTest(true), Y.buffers.depth.setMask(true), Y.buffers.color.setMask(true), Y.setPolygonOffset(false);
      }
      function zu(E, U, z, k) {
        if ((z.isScene === true ? z.overrideMaterial : null) !== null)
          return;
        p.state.transmissionRenderTarget[k.id] === undefined && (p.state.transmissionRenderTarget[k.id] = new hn(1, 1, { generateMipmaps: true, type: j.has("EXT_color_buffer_half_float") || j.has("EXT_color_buffer_float") ? Us : xn, minFilter: In, samples: 4, stencilBuffer: r, resolveDepthBuffer: false, resolveStencilBuffer: false, colorSpace: Qt.workingColorSpace }));
        let st = p.state.transmissionRenderTarget[k.id], ft = k.viewport || L;
        st.setSize(ft.z * x.transmissionResolutionScale, ft.w * x.transmissionResolutionScale);
        let At = x.getRenderTarget(), Mt = x.getActiveCubeFace(), Ot = x.getActiveMipmapLevel();
        x.setRenderTarget(st), x.getClearColor(V), Z = x.getClearAlpha(), Z < 1 && x.setClearColor(16777215, 0.5), x.clear(), jt && Q.render(z);
        let Bt = x.toneMapping;
        x.toneMapping = qn;
        let Pt = k.viewport;
        if (k.viewport !== undefined && (k.viewport = undefined), p.setupLightsView(k), rt === true && Et.setGlobalState(x.clippingPlanes, k), Kr(E, z, k), vt.updateMultisampleRenderTarget(st), vt.updateRenderTargetMipmap(st), j.has("WEBGL_multisampled_render_to_texture") === false) {
          let $t = false;
          for (let oe = 0, me = U.length;oe < me; oe++) {
            let ue = U[oe], le = ue.object, Dt = ue.geometry, fe = ue.material, ee = ue.group;
            if (fe.side === Rn && le.layers.test(k.layers)) {
              let Ze = fe.side;
              fe.side = Ve, fe.needsUpdate = true, ku(le, z, k, Dt, fe, ee), fe.side = Ze, fe.needsUpdate = true, $t = true;
            }
          }
          $t === true && (vt.updateMultisampleRenderTarget(st), vt.updateRenderTargetMipmap(st));
        }
        x.setRenderTarget(At, Mt, Ot), x.setClearColor(V, Z), Pt !== undefined && (k.viewport = Pt), x.toneMapping = Bt;
      }
      function Kr(E, U, z) {
        let k = U.isScene === true ? U.overrideMaterial : null;
        for (let N = 0, st = E.length;N < st; N++) {
          let ft = E[N], At = ft.object, Mt = ft.geometry, Ot = ft.group, Bt = ft.material;
          Bt.allowOverride === true && k !== null && (Bt = k), At.layers.test(z.layers) && ku(At, U, z, Mt, Bt, Ot);
        }
      }
      function ku(E, U, z, k, N, st) {
        E.onBeforeRender(x, U, z, k, N, st), E.modelViewMatrix.multiplyMatrices(z.matrixWorldInverse, E.matrixWorld), E.normalMatrix.getNormalMatrix(E.modelViewMatrix), N.onBeforeRender(x, U, z, k, E, st), N.transparent === true && N.side === Rn && N.forceSinglePass === false ? (N.side = Ve, N.needsUpdate = true, x.renderBufferDirect(z, U, k, N, E, st), N.side = Hn, N.needsUpdate = true, x.renderBufferDirect(z, U, k, N, E, st), N.side = Rn) : x.renderBufferDirect(z, U, k, N, E, st), E.onAfterRender(x, U, z, k, N, st);
      }
      function Qr(E, U, z) {
        U.isScene !== true && (U = ce);
        let k = nt.get(E), N = p.state.lights, st = p.state.shadowsArray, ft = N.state.version, At = K.getParameters(E, N.state, st, U, z), Mt = K.getProgramCacheKey(At), Ot = k.programs;
        k.environment = E.isMeshStandardMaterial ? U.environment : null, k.fog = U.fog, k.envMap = (E.isMeshStandardMaterial ? C : Vt).get(E.envMap || k.environment), k.envMapRotation = k.environment !== null && E.envMap === null ? U.environmentRotation : E.envMapRotation, Ot === undefined && (E.addEventListener("dispose", Tt), Ot = new Map, k.programs = Ot);
        let Bt = Ot.get(Mt);
        if (Bt !== undefined) {
          if (k.currentProgram === Bt && k.lightsStateVersion === ft)
            return Hu(E, At), Bt;
        } else
          At.uniforms = K.getUniforms(E), E.onBeforeCompile(At, x), Bt = K.acquireProgram(At, Mt), Ot.set(Mt, Bt), k.uniforms = At.uniforms;
        let Pt = k.uniforms;
        return (!E.isShaderMaterial && !E.isRawShaderMaterial || E.clipping === true) && (Pt.clippingPlanes = Et.uniform), Hu(E, At), k.needsLights = Up(E), k.lightsStateVersion = ft, k.needsLights && (Pt.ambientLightColor.value = N.state.ambient, Pt.lightProbe.value = N.state.probe, Pt.directionalLights.value = N.state.directional, Pt.directionalLightShadows.value = N.state.directionalShadow, Pt.spotLights.value = N.state.spot, Pt.spotLightShadows.value = N.state.spotShadow, Pt.rectAreaLights.value = N.state.rectArea, Pt.ltc_1.value = N.state.rectAreaLTC1, Pt.ltc_2.value = N.state.rectAreaLTC2, Pt.pointLights.value = N.state.point, Pt.pointLightShadows.value = N.state.pointShadow, Pt.hemisphereLights.value = N.state.hemi, Pt.directionalShadowMap.value = N.state.directionalShadowMap, Pt.directionalShadowMatrix.value = N.state.directionalShadowMatrix, Pt.spotShadowMap.value = N.state.spotShadowMap, Pt.spotLightMatrix.value = N.state.spotLightMatrix, Pt.spotLightMap.value = N.state.spotLightMap, Pt.pointShadowMap.value = N.state.pointShadowMap, Pt.pointShadowMatrix.value = N.state.pointShadowMatrix), k.currentProgram = Bt, k.uniformsList = null, Bt;
      }
      function Vu(E) {
        if (E.uniformsList === null) {
          let U = E.currentProgram.getUniforms();
          E.uniformsList = zs.seqWithValue(U.seq, E.uniforms);
        }
        return E.uniformsList;
      }
      function Hu(E, U) {
        let z = nt.get(E);
        z.outputColorSpace = U.outputColorSpace, z.batching = U.batching, z.batchingColor = U.batchingColor, z.instancing = U.instancing, z.instancingColor = U.instancingColor, z.instancingMorph = U.instancingMorph, z.skinning = U.skinning, z.morphTargets = U.morphTargets, z.morphNormals = U.morphNormals, z.morphColors = U.morphColors, z.morphTargetsCount = U.morphTargetsCount, z.numClippingPlanes = U.numClippingPlanes, z.numIntersection = U.numClipIntersection, z.vertexAlphas = U.vertexAlphas, z.vertexTangents = U.vertexTangents, z.toneMapping = U.toneMapping;
      }
      function Lp(E, U, z, k, N) {
        U.isScene !== true && (U = ce), vt.resetTextureUnits();
        let st = U.fog, ft = k.isMeshStandardMaterial ? U.environment : null, At = P === null ? x.outputColorSpace : P.isXRRenderTarget === true ? P.texture.colorSpace : Li, Mt = (k.isMeshStandardMaterial ? C : Vt).get(k.envMap || ft), Ot = k.vertexColors === true && !!z.attributes.color && z.attributes.color.itemSize === 4, Bt = !!z.attributes.tangent && (!!k.normalMap || k.anisotropy > 0), Pt = !!z.morphAttributes.position, $t = !!z.morphAttributes.normal, oe = !!z.morphAttributes.color, me = qn;
        k.toneMapped && (P === null || P.isXRRenderTarget === true) && (me = x.toneMapping);
        let ue = z.morphAttributes.position || z.morphAttributes.normal || z.morphAttributes.color, le = ue !== undefined ? ue.length : 0, Dt = nt.get(k), fe = p.state.lights;
        if (rt === true && (Rt === true || E !== M)) {
          let Oe = E === M && k.id === b;
          Et.setState(k, E, Oe);
        }
        let ee = false;
        k.version === Dt.__version ? (Dt.needsLights && Dt.lightsStateVersion !== fe.state.version || Dt.outputColorSpace !== At || N.isBatchedMesh && Dt.batching === false || !N.isBatchedMesh && Dt.batching === true || N.isBatchedMesh && Dt.batchingColor === true && N.colorTexture === null || N.isBatchedMesh && Dt.batchingColor === false && N.colorTexture !== null || N.isInstancedMesh && Dt.instancing === false || !N.isInstancedMesh && Dt.instancing === true || N.isSkinnedMesh && Dt.skinning === false || !N.isSkinnedMesh && Dt.skinning === true || N.isInstancedMesh && Dt.instancingColor === true && N.instanceColor === null || N.isInstancedMesh && Dt.instancingColor === false && N.instanceColor !== null || N.isInstancedMesh && Dt.instancingMorph === true && N.morphTexture === null || N.isInstancedMesh && Dt.instancingMorph === false && N.morphTexture !== null || Dt.envMap !== Mt || k.fog === true && Dt.fog !== st || Dt.numClippingPlanes !== undefined && (Dt.numClippingPlanes !== Et.numPlanes || Dt.numIntersection !== Et.numIntersection) || Dt.vertexAlphas !== Ot || Dt.vertexTangents !== Bt || Dt.morphTargets !== Pt || Dt.morphNormals !== $t || Dt.morphColors !== oe || Dt.toneMapping !== me || Dt.morphTargetsCount !== le) && (ee = true) : (ee = true, Dt.__version = k.version);
        let Ze = Dt.currentProgram;
        ee === true && (Ze = Qr(k, U, N));
        let $i = false, Je = false, Vs = false, de = Ze.getUniforms(), nn = Dt.uniforms;
        if (Y.useProgram(Ze.program) && ($i = true, Je = true, Vs = true), k.id !== b && (b = k.id, Je = true), $i || M !== E) {
          Y.buffers.depth.getReversed() ? (pt.copy(E.projectionMatrix), Wf(pt), Xf(pt), de.setValue(A, "projectionMatrix", pt)) : de.setValue(A, "projectionMatrix", E.projectionMatrix), de.setValue(A, "viewMatrix", E.matrixWorldInverse);
          let He = de.map.cameraPosition;
          He !== undefined && He.setValue(A, Yt.setFromMatrixPosition(E.matrixWorld)), ot.logarithmicDepthBuffer && de.setValue(A, "logDepthBufFC", 2 / (Math.log(E.far + 1) / Math.LN2)), (k.isMeshPhongMaterial || k.isMeshToonMaterial || k.isMeshLambertMaterial || k.isMeshBasicMaterial || k.isMeshStandardMaterial || k.isShaderMaterial) && de.setValue(A, "isOrthographic", E.isOrthographicCamera === true), M !== E && (M = E, Je = true, Vs = true);
        }
        if (N.isSkinnedMesh) {
          de.setOptional(A, N, "bindMatrix"), de.setOptional(A, N, "bindMatrixInverse");
          let Oe = N.skeleton;
          Oe && (Oe.boneTexture === null && Oe.computeBoneTexture(), de.setValue(A, "boneTexture", Oe.boneTexture, vt));
        }
        N.isBatchedMesh && (de.setOptional(A, N, "batchingTexture"), de.setValue(A, "batchingTexture", N._matricesTexture, vt), de.setOptional(A, N, "batchingIdTexture"), de.setValue(A, "batchingIdTexture", N._indirectTexture, vt), de.setOptional(A, N, "batchingColorTexture"), N._colorsTexture !== null && de.setValue(A, "batchingColorTexture", N._colorsTexture, vt));
        let sn = z.morphAttributes;
        if ((sn.position !== undefined || sn.normal !== undefined || sn.color !== undefined) && yt.update(N, z, Ze), (Je || Dt.receiveShadow !== N.receiveShadow) && (Dt.receiveShadow = N.receiveShadow, de.setValue(A, "receiveShadow", N.receiveShadow)), k.isMeshGouraudMaterial && k.envMap !== null && (nn.envMap.value = Mt, nn.flipEnvMap.value = Mt.isCubeTexture && Mt.isRenderTargetTexture === false ? -1 : 1), k.isMeshStandardMaterial && k.envMap === null && U.environment !== null && (nn.envMapIntensity.value = U.environmentIntensity), Je && (de.setValue(A, "toneMappingExposure", x.toneMappingExposure), Dt.needsLights && Dp(nn, Vs), st && k.fog === true && X.refreshFogUniforms(nn, st), X.refreshMaterialUniforms(nn, k, G, et, p.state.transmissionRenderTarget[E.id]), zs.upload(A, Vu(Dt), nn, vt)), k.isShaderMaterial && k.uniformsNeedUpdate === true && (zs.upload(A, Vu(Dt), nn, vt), k.uniformsNeedUpdate = false), k.isSpriteMaterial && de.setValue(A, "center", N.center), de.setValue(A, "modelViewMatrix", N.modelViewMatrix), de.setValue(A, "normalMatrix", N.normalMatrix), de.setValue(A, "modelMatrix", N.matrixWorld), k.isShaderMaterial || k.isRawShaderMaterial) {
          let Oe = k.uniformsGroups;
          for (let He = 0, Ql = Oe.length;He < Ql; He++) {
            let di = Oe[He];
            D.update(di, Ze), D.bind(di, Ze);
          }
        }
        return Ze;
      }
      function Dp(E, U) {
        E.ambientLightColor.needsUpdate = U, E.lightProbe.needsUpdate = U, E.directionalLights.needsUpdate = U, E.directionalLightShadows.needsUpdate = U, E.pointLights.needsUpdate = U, E.pointLightShadows.needsUpdate = U, E.spotLights.needsUpdate = U, E.spotLightShadows.needsUpdate = U, E.rectAreaLights.needsUpdate = U, E.hemisphereLights.needsUpdate = U;
      }
      function Up(E) {
        return E.isMeshLambertMaterial || E.isMeshToonMaterial || E.isMeshPhongMaterial || E.isMeshStandardMaterial || E.isShadowMaterial || E.isShaderMaterial && E.lights === true;
      }
      this.getActiveCubeFace = function() {
        return T;
      }, this.getActiveMipmapLevel = function() {
        return I;
      }, this.getRenderTarget = function() {
        return P;
      }, this.setRenderTargetTextures = function(E, U, z) {
        let k = nt.get(E);
        k.__autoAllocateDepthBuffer = E.resolveDepthBuffer === false, k.__autoAllocateDepthBuffer === false && (k.__useRenderToTexture = false), nt.get(E.texture).__webglTexture = U, nt.get(E.depthTexture).__webglTexture = k.__autoAllocateDepthBuffer ? undefined : z, k.__hasExternalTextures = true;
      }, this.setRenderTargetFramebuffer = function(E, U) {
        let z = nt.get(E);
        z.__webglFramebuffer = U, z.__useDefaultFramebuffer = U === undefined;
      };
      let Np = A.createFramebuffer();
      this.setRenderTarget = function(E, U = 0, z = 0) {
        P = E, T = U, I = z;
        let k = true, N = null, st = false, ft = false;
        if (E) {
          let Mt = nt.get(E);
          if (Mt.__useDefaultFramebuffer !== undefined)
            Y.bindFramebuffer(A.FRAMEBUFFER, null), k = false;
          else if (Mt.__webglFramebuffer === undefined)
            vt.setupRenderTarget(E);
          else if (Mt.__hasExternalTextures)
            vt.rebindTextures(E, nt.get(E.texture).__webglTexture, nt.get(E.depthTexture).__webglTexture);
          else if (E.depthBuffer) {
            let Pt = E.depthTexture;
            if (Mt.__boundDepthTexture !== Pt) {
              if (Pt !== null && nt.has(Pt) && (E.width !== Pt.image.width || E.height !== Pt.image.height))
                throw new Error("WebGLRenderTarget: Attached DepthTexture is initialized to the incorrect size.");
              vt.setupDepthRenderbuffer(E);
            }
          }
          let Ot = E.texture;
          (Ot.isData3DTexture || Ot.isDataArrayTexture || Ot.isCompressedArrayTexture) && (ft = true);
          let Bt = nt.get(E).__webglFramebuffer;
          E.isWebGLCubeRenderTarget ? (Array.isArray(Bt[U]) ? N = Bt[U][z] : N = Bt[U], st = true) : E.samples > 0 && vt.useMultisampledRTT(E) === false ? N = nt.get(E).__webglMultisampledFramebuffer : Array.isArray(Bt) ? N = Bt[z] : N = Bt, L.copy(E.viewport), B.copy(E.scissor), O = E.scissorTest;
        } else
          L.copy(bt).multiplyScalar(G).floor(), B.copy(Wt).multiplyScalar(G).floor(), O = Kt;
        if (z !== 0 && (N = Np), Y.bindFramebuffer(A.FRAMEBUFFER, N) && k && Y.drawBuffers(E, N), Y.viewport(L), Y.scissor(B), Y.setScissorTest(O), st) {
          let Mt = nt.get(E.texture);
          A.framebufferTexture2D(A.FRAMEBUFFER, A.COLOR_ATTACHMENT0, A.TEXTURE_CUBE_MAP_POSITIVE_X + U, Mt.__webglTexture, z);
        } else if (ft) {
          let Mt = nt.get(E.texture), Ot = U;
          A.framebufferTextureLayer(A.FRAMEBUFFER, A.COLOR_ATTACHMENT0, Mt.__webglTexture, z, Ot);
        } else if (E !== null && z !== 0) {
          let Mt = nt.get(E.texture);
          A.framebufferTexture2D(A.FRAMEBUFFER, A.COLOR_ATTACHMENT0, A.TEXTURE_2D, Mt.__webglTexture, z);
        }
        b = -1;
      }, this.readRenderTargetPixels = function(E, U, z, k, N, st, ft, At = 0) {
        if (!(E && E.isWebGLRenderTarget)) {
          console.error("THREE.WebGLRenderer.readRenderTargetPixels: renderTarget is not THREE.WebGLRenderTarget.");
          return;
        }
        let Mt = nt.get(E).__webglFramebuffer;
        if (E.isWebGLCubeRenderTarget && ft !== undefined && (Mt = Mt[ft]), Mt) {
          Y.bindFramebuffer(A.FRAMEBUFFER, Mt);
          try {
            let Ot = E.textures[At], Bt = Ot.format, Pt = Ot.type;
            if (!ot.textureFormatReadable(Bt)) {
              console.error("THREE.WebGLRenderer.readRenderTargetPixels: renderTarget is not in RGBA or implementation defined format.");
              return;
            }
            if (!ot.textureTypeReadable(Pt)) {
              console.error("THREE.WebGLRenderer.readRenderTargetPixels: renderTarget is not in UnsignedByteType or implementation defined type.");
              return;
            }
            U >= 0 && U <= E.width - k && z >= 0 && z <= E.height - N && (E.textures.length > 1 && A.readBuffer(A.COLOR_ATTACHMENT0 + At), A.readPixels(U, z, k, N, ht.convert(Bt), ht.convert(Pt), st));
          } finally {
            let Ot = P !== null ? nt.get(P).__webglFramebuffer : null;
            Y.bindFramebuffer(A.FRAMEBUFFER, Ot);
          }
        }
      }, this.readRenderTargetPixelsAsync = async function(E, U, z, k, N, st, ft, At = 0) {
        if (!(E && E.isWebGLRenderTarget))
          throw new Error("THREE.WebGLRenderer.readRenderTargetPixels: renderTarget is not THREE.WebGLRenderTarget.");
        let Mt = nt.get(E).__webglFramebuffer;
        if (E.isWebGLCubeRenderTarget && ft !== undefined && (Mt = Mt[ft]), Mt)
          if (U >= 0 && U <= E.width - k && z >= 0 && z <= E.height - N) {
            Y.bindFramebuffer(A.FRAMEBUFFER, Mt);
            let Ot = E.textures[At], Bt = Ot.format, Pt = Ot.type;
            if (!ot.textureFormatReadable(Bt))
              throw new Error("THREE.WebGLRenderer.readRenderTargetPixelsAsync: renderTarget is not in RGBA or implementation defined format.");
            if (!ot.textureTypeReadable(Pt))
              throw new Error("THREE.WebGLRenderer.readRenderTargetPixelsAsync: renderTarget is not in UnsignedByteType or implementation defined type.");
            let $t = A.createBuffer();
            A.bindBuffer(A.PIXEL_PACK_BUFFER, $t), A.bufferData(A.PIXEL_PACK_BUFFER, st.byteLength, A.STREAM_READ), E.textures.length > 1 && A.readBuffer(A.COLOR_ATTACHMENT0 + At), A.readPixels(U, z, k, N, ht.convert(Bt), ht.convert(Pt), 0);
            let oe = P !== null ? nt.get(P).__webglFramebuffer : null;
            Y.bindFramebuffer(A.FRAMEBUFFER, oe);
            let me = A.fenceSync(A.SYNC_GPU_COMMANDS_COMPLETE, 0);
            return A.flush(), await Gf(A, me, 4), A.bindBuffer(A.PIXEL_PACK_BUFFER, $t), A.getBufferSubData(A.PIXEL_PACK_BUFFER, 0, st), A.deleteBuffer($t), A.deleteSync(me), st;
          } else
            throw new Error("THREE.WebGLRenderer.readRenderTargetPixelsAsync: requested read bounds are out of range.");
      }, this.copyFramebufferToTexture = function(E, U = null, z = 0) {
        let k = Math.pow(2, -z), N = Math.floor(E.image.width * k), st = Math.floor(E.image.height * k), ft = U !== null ? U.x : 0, At = U !== null ? U.y : 0;
        vt.setTexture2D(E, 0), A.copyTexSubImage2D(A.TEXTURE_2D, z, 0, 0, ft, At, N, st), Y.unbindTexture();
      };
      let Fp = A.createFramebuffer(), Op = A.createFramebuffer();
      this.copyTextureToTexture = function(E, U, z = null, k = null, N = 0, st = null) {
        st === null && (N !== 0 ? (Ui("WebGLRenderer: copyTextureToTexture function signature has changed to support src and dst mipmap levels."), st = N, N = 0) : st = 0);
        let ft, At, Mt, Ot, Bt, Pt, $t, oe, me, ue = E.isCompressedTexture ? E.mipmaps[st] : E.image;
        if (z !== null)
          ft = z.max.x - z.min.x, At = z.max.y - z.min.y, Mt = z.isBox3 ? z.max.z - z.min.z : 1, Ot = z.min.x, Bt = z.min.y, Pt = z.isBox3 ? z.min.z : 0;
        else {
          let sn = Math.pow(2, -N);
          ft = Math.floor(ue.width * sn), At = Math.floor(ue.height * sn), E.isDataArrayTexture ? Mt = ue.depth : E.isData3DTexture ? Mt = Math.floor(ue.depth * sn) : Mt = 1, Ot = 0, Bt = 0, Pt = 0;
        }
        k !== null ? ($t = k.x, oe = k.y, me = k.z) : ($t = 0, oe = 0, me = 0);
        let le = ht.convert(U.format), Dt = ht.convert(U.type), fe;
        U.isData3DTexture ? (vt.setTexture3D(U, 0), fe = A.TEXTURE_3D) : U.isDataArrayTexture || U.isCompressedArrayTexture ? (vt.setTexture2DArray(U, 0), fe = A.TEXTURE_2D_ARRAY) : (vt.setTexture2D(U, 0), fe = A.TEXTURE_2D), A.pixelStorei(A.UNPACK_FLIP_Y_WEBGL, U.flipY), A.pixelStorei(A.UNPACK_PREMULTIPLY_ALPHA_WEBGL, U.premultiplyAlpha), A.pixelStorei(A.UNPACK_ALIGNMENT, U.unpackAlignment);
        let ee = A.getParameter(A.UNPACK_ROW_LENGTH), Ze = A.getParameter(A.UNPACK_IMAGE_HEIGHT), $i = A.getParameter(A.UNPACK_SKIP_PIXELS), Je = A.getParameter(A.UNPACK_SKIP_ROWS), Vs = A.getParameter(A.UNPACK_SKIP_IMAGES);
        A.pixelStorei(A.UNPACK_ROW_LENGTH, ue.width), A.pixelStorei(A.UNPACK_IMAGE_HEIGHT, ue.height), A.pixelStorei(A.UNPACK_SKIP_PIXELS, Ot), A.pixelStorei(A.UNPACK_SKIP_ROWS, Bt), A.pixelStorei(A.UNPACK_SKIP_IMAGES, Pt);
        let de = E.isDataArrayTexture || E.isData3DTexture, nn = U.isDataArrayTexture || U.isData3DTexture;
        if (E.isDepthTexture) {
          let sn = nt.get(E), Oe = nt.get(U), He = nt.get(sn.__renderTarget), Ql = nt.get(Oe.__renderTarget);
          Y.bindFramebuffer(A.READ_FRAMEBUFFER, He.__webglFramebuffer), Y.bindFramebuffer(A.DRAW_FRAMEBUFFER, Ql.__webglFramebuffer);
          for (let di = 0;di < Mt; di++)
            de && (A.framebufferTextureLayer(A.READ_FRAMEBUFFER, A.COLOR_ATTACHMENT0, nt.get(E).__webglTexture, N, Pt + di), A.framebufferTextureLayer(A.DRAW_FRAMEBUFFER, A.COLOR_ATTACHMENT0, nt.get(U).__webglTexture, st, me + di)), A.blitFramebuffer(Ot, Bt, ft, At, $t, oe, ft, At, A.DEPTH_BUFFER_BIT, A.NEAREST);
          Y.bindFramebuffer(A.READ_FRAMEBUFFER, null), Y.bindFramebuffer(A.DRAW_FRAMEBUFFER, null);
        } else if (N !== 0 || E.isRenderTargetTexture || nt.has(E)) {
          let sn = nt.get(E), Oe = nt.get(U);
          Y.bindFramebuffer(A.READ_FRAMEBUFFER, Fp), Y.bindFramebuffer(A.DRAW_FRAMEBUFFER, Op);
          for (let He = 0;He < Mt; He++)
            de ? A.framebufferTextureLayer(A.READ_FRAMEBUFFER, A.COLOR_ATTACHMENT0, sn.__webglTexture, N, Pt + He) : A.framebufferTexture2D(A.READ_FRAMEBUFFER, A.COLOR_ATTACHMENT0, A.TEXTURE_2D, sn.__webglTexture, N), nn ? A.framebufferTextureLayer(A.DRAW_FRAMEBUFFER, A.COLOR_ATTACHMENT0, Oe.__webglTexture, st, me + He) : A.framebufferTexture2D(A.DRAW_FRAMEBUFFER, A.COLOR_ATTACHMENT0, A.TEXTURE_2D, Oe.__webglTexture, st), N !== 0 ? A.blitFramebuffer(Ot, Bt, ft, At, $t, oe, ft, At, A.COLOR_BUFFER_BIT, A.NEAREST) : nn ? A.copyTexSubImage3D(fe, st, $t, oe, me + He, Ot, Bt, ft, At) : A.copyTexSubImage2D(fe, st, $t, oe, Ot, Bt, ft, At);
          Y.bindFramebuffer(A.READ_FRAMEBUFFER, null), Y.bindFramebuffer(A.DRAW_FRAMEBUFFER, null);
        } else
          nn ? E.isDataTexture || E.isData3DTexture ? A.texSubImage3D(fe, st, $t, oe, me, ft, At, Mt, le, Dt, ue.data) : U.isCompressedArrayTexture ? A.compressedTexSubImage3D(fe, st, $t, oe, me, ft, At, Mt, le, ue.data) : A.texSubImage3D(fe, st, $t, oe, me, ft, At, Mt, le, Dt, ue) : E.isDataTexture ? A.texSubImage2D(A.TEXTURE_2D, st, $t, oe, ft, At, le, Dt, ue.data) : E.isCompressedTexture ? A.compressedTexSubImage2D(A.TEXTURE_2D, st, $t, oe, ue.width, ue.height, le, ue.data) : A.texSubImage2D(A.TEXTURE_2D, st, $t, oe, ft, At, le, Dt, ue);
        A.pixelStorei(A.UNPACK_ROW_LENGTH, ee), A.pixelStorei(A.UNPACK_IMAGE_HEIGHT, Ze), A.pixelStorei(A.UNPACK_SKIP_PIXELS, $i), A.pixelStorei(A.UNPACK_SKIP_ROWS, Je), A.pixelStorei(A.UNPACK_SKIP_IMAGES, Vs), st === 0 && U.generateMipmaps && A.generateMipmap(fe), Y.unbindTexture();
      }, this.copyTextureToTexture3D = function(E, U, z = null, k = null, N = 0) {
        return Ui('WebGLRenderer: copyTextureToTexture3D function has been deprecated. Use "copyTextureToTexture" instead.'), this.copyTextureToTexture(E, U, z, k, N);
      }, this.initRenderTarget = function(E) {
        nt.get(E).__webglFramebuffer === undefined && vt.setupRenderTarget(E);
      }, this.initTexture = function(E) {
        E.isCubeTexture ? vt.setTextureCube(E, 0) : E.isData3DTexture ? vt.setTexture3D(E, 0) : E.isDataArrayTexture || E.isCompressedArrayTexture ? vt.setTexture2DArray(E, 0) : vt.setTexture2D(E, 0), Y.unbindTexture();
      }, this.resetState = function() {
        T = 0, I = 0, P = null, Y.reset(), zt.reset();
      }, typeof __THREE_DEVTOOLS__ < "u" && __THREE_DEVTOOLS__.dispatchEvent(new CustomEvent("observe", { detail: this }));
    }
    get coordinateSystem() {
      return on;
    }
    get outputColorSpace() {
      return this._outputColorSpace;
    }
    set outputColorSpace(t) {
      this._outputColorSpace = t;
      let e = this.getContext();
      e.drawingBufferColorSpace = Qt._getDrawingBufferColorSpace(t), e.unpackColorSpace = Qt._getUnpackColorSpace();
    }
  };
  /*! Bundled license information:
  
  three/build/three.core.js:
  three/build/three.module.js:
    (**
     * @license
     * Copyright 2010-2025 Three.js Authors
     * SPDX-License-Identifier: MIT
     *)
  */

  // apps/moba-3d/src/audio/sfx.js
  var VOICE_POOL_SIZE = 8;
  var CUES = {
    attack_sword: [{ f0: 420, f1: 145, ms: 72, wave: "triangle", gain: 0.15 }],
    attack_blade: [{ f0: 710, f1: 230, ms: 54, wave: "triangle", gain: 0.14 }],
    attack_bow: [{ f0: 790, f1: 350, ms: 48, wave: "sine", gain: 0.12 }],
    attack_magic: [{ f0: 510, f1: 880, ms: 66, wave: "sine", gain: 0.13 }],
    attack_tank: [{ f0: 215, f1: 92, ms: 88, wave: "triangle", gain: 0.16 }],
    hit_soft: [{ f0: 260, f1: 115, ms: 46, wave: "sine", gain: 0.11 }],
    hit_crit: [
      { f0: 320, f1: 118, ms: 78, wave: "triangle", gain: 0.16, delay: 0 },
      { f0: 980, f1: 610, ms: 62, wave: "sine", gain: 0.12, delay: 18 }
    ],
    skill1: [
      { f0: 340, f1: 760, ms: 92, wave: "triangle", gain: 0.15, delay: 0 },
      { f0: 690, f1: 250, ms: 110, wave: "sine", gain: 0.13, delay: 44 }
    ],
    skill2_dash: [
      { f0: 255, f1: 640, ms: 82, wave: "sine", gain: 0.14, delay: 0 },
      { f0: 540, f1: 175, ms: 96, wave: "triangle", gain: 0.15, delay: 52 }
    ],
    ult_starfall: [
      { f0: 185, f1: 540, ms: 135, wave: "triangle", gain: 0.16, delay: 0 },
      { f0: 780, f1: 215, ms: 185, wave: "triangle", gain: 0.17, delay: 125 },
      { f0: 138, f1: 66, ms: 225, wave: "sine", gain: 0.17, delay: 155 }
    ],
    flash: [{ f0: 620, f1: 1340, ms: 84, wave: "sine", gain: 0.14 }],
    heal: [
      { f0: 523.25, f1: 659.25, ms: 88, wave: "sine", gain: 0.13, delay: 0 },
      { f0: 659.25, f1: 783.99, ms: 125, wave: "sine", gain: 0.13, delay: 72 }
    ],
    recall: [{ f0: 440, f1: 660, ms: 140, wave: "sine", gain: 0.11 }],
    tower_warn: [
      { f0: 880, f1: 880, ms: 68, wave: "triangle", gain: 0.16, delay: 0 },
      { f0: 988, f1: 988, ms: 82, wave: "triangle", gain: 0.16, delay: 90 }
    ],
    tower_shot: [{ f0: 310, f1: 128, ms: 92, wave: "triangle", gain: 0.13 }],
    level_up: [
      { f0: 523.25, f1: 523.25, ms: 62, wave: "triangle", gain: 0.13, delay: 0 },
      { f0: 659.25, f1: 659.25, ms: 62, wave: "triangle", gain: 0.13, delay: 62 },
      { f0: 783.99, f1: 1046.5, ms: 135, wave: "sine", gain: 0.14, delay: 124 }
    ],
    kill_fanfare: [
      { f0: 440, f1: 554.37, ms: 88, wave: "triangle", gain: 0.15, delay: 0 },
      { f0: 659.25, f1: 880, ms: 175, wave: "triangle", gain: 0.16, delay: 84 }
    ],
    victory: [
      { f0: 523.25, f1: 523.25, ms: 105, wave: "triangle", gain: 0.15, delay: 0 },
      { f0: 659.25, f1: 659.25, ms: 105, wave: "triangle", gain: 0.15, delay: 105 },
      { f0: 783.99, f1: 1046.5, ms: 260, wave: "triangle", gain: 0.16, delay: 210 }
    ],
    defeat: [
      { f0: 392, f1: 349.23, ms: 145, wave: "triangle", gain: 0.15, delay: 0 },
      { f0: 329.63, f1: 220, ms: 255, wave: "sine", gain: 0.15, delay: 145 }
    ],
    ui_tap: [{ f0: 640, f1: 780, ms: 32, wave: "sine", gain: 0.1 }]
  };
  var MIN_INTERVAL_MS = {
    attack_sword: 70,
    attack_blade: 65,
    attack_bow: 65,
    attack_magic: 70,
    attack_tank: 80,
    hit_soft: 55,
    hit_crit: 80,
    tower_shot: 120,
    tower_warn: 450,
    skill1: 90,
    skill2_dash: 90,
    ult_starfall: 160
  };

  class SfxEngine {
    constructor() {
      this.muted = false;
      this.blanked = false;
      this.disposed = false;
      this.masterVolume = 0.8;
      this.ctx = null;
      this.masterGain = null;
      this.compressor = null;
      this.voiceGains = [];
      this.voiceCursor = 0;
      this.lastPlayed = Object.create(null);
      this.pendingTimers = [];
      this.playCount = 0;
      this.hasHostTone = Boolean(typeof window !== "undefined" && window.baize && typeof window.baize.webAudioPlayTone === "function");
      this._initWebAudio();
    }
    _initWebAudio() {
      if (typeof window === "undefined")
        return;
      const AC = window.AudioContext || window.webkitAudioContext;
      if (!AC)
        return;
      try {
        this.ctx = new AC({ sampleRate: 48000, latencyHint: "interactive" });
        this.compressor = this.ctx.createDynamicsCompressor();
        this.compressor.threshold.value = -14;
        this.compressor.knee.value = 12;
        this.compressor.ratio.value = 6;
        this.compressor.attack.value = 0.002;
        this.compressor.release.value = 0.09;
        this.masterGain = this.ctx.createGain();
        this.masterGain.gain.value = this.masterVolume;
        this.masterGain.connect(this.compressor);
        this.compressor.connect(this.ctx.destination);
        this.voiceGains = [];
        for (let i = 0;i < VOICE_POOL_SIZE; i++) {
          const g = this.ctx.createGain();
          g.gain.value = 0;
          g.connect(this.masterGain);
          this.voiceGains.push(g);
        }
      } catch (_) {
        this.ctx = null;
        this.masterGain = null;
        this.voiceGains = [];
      }
    }
    getBackendName() {
      if (this.hasHostTone && (!this.ctx || this.ctx.state !== "running")) {
        return "baize-host-tone";
      }
      if (this.ctx) {
        return "webaudio-48k:" + this.ctx.state;
      }
      return this.hasHostTone ? "baize-host-tone" : "silent";
    }
    unlock() {
      if (this.disposed || this.muted || this.blanked)
        return;
      if (!this.hasHostTone && typeof window !== "undefined" && window.baize && typeof window.baize.webAudioPlayTone === "function") {
        this.hasHostTone = true;
      }
      if (this.ctx && this.ctx.state === "suspended") {
        try {
          const p = this.ctx.resume();
          if (p && typeof p.catch === "function")
            p.catch(function() {});
        } catch (_) {}
      }
    }
    setMuted(muted) {
      this.muted = Boolean(muted);
      if (this.masterGain && this.ctx) {
        const now = this.ctx.currentTime;
        this.masterGain.gain.cancelScheduledValues(now);
        this.masterGain.gain.setTargetAtTime(this.muted || this.blanked ? 0 : this.masterVolume, now, 0.006);
      }
      if (typeof window !== "undefined" && window.baize && typeof window.baize.webAudioSetMuted === "function") {
        try {
          const p = window.baize.webAudioSetMuted(this.muted || this.blanked);
          if (p && typeof p.catch === "function")
            p.catch(function() {});
        } catch (_) {}
      }
    }
    toggleMuted() {
      this.setMuted(!this.muted);
      if (!this.muted)
        this.play("ui_tap");
      return this.muted;
    }
    setBlanked(blanked) {
      this.blanked = Boolean(blanked);
      this.setMuted(this.muted);
      if (this.ctx && !this.disposed) {
        try {
          if (this.blanked && this.ctx.state === "running" && typeof this.ctx.suspend === "function") {
            const p = this.ctx.suspend();
            if (p && typeof p.catch === "function")
              p.catch(function() {});
          } else if (!this.blanked && !this.muted && this.ctx.state === "suspended" && typeof this.ctx.resume === "function") {
            const p2 = this.ctx.resume();
            if (p2 && typeof p2.catch === "function")
              p2.catch(function() {});
          }
        } catch (_) {}
      }
    }
    play(cueName, distanceAtten) {
      if (this.disposed || this.muted || this.blanked)
        return;
      const notes = CUES[cueName];
      if (!notes)
        return;
      const nowMs = performance.now();
      const minGap = MIN_INTERVAL_MS[cueName] || 35;
      const prev = this.lastPlayed[cueName] || 0;
      if (nowMs - prev < minGap)
        return;
      this.lastPlayed[cueName] = nowMs;
      const atten = distanceAtten === undefined ? 1 : Math.max(0.22, Math.min(1, distanceAtten));
      if (atten <= 0.23)
        return;
      this.playCount++;
      if (!this.hasHostTone && typeof window !== "undefined" && window.baize && typeof window.baize.webAudioPlayTone === "function") {
        this.hasHostTone = true;
      }
      const useWebAudio = Boolean(this.ctx && this.masterGain && this.voiceGains.length === VOICE_POOL_SIZE && this.ctx.state === "running");
      if (useWebAudio) {
        const baseT = this.ctx.currentTime;
        for (let i = 0;i < notes.length; i++) {
          this._scheduleWebAudioNote(notes[i], baseT, atten);
        }
        return;
      }
      if (this.ctx && this.ctx.state === "suspended") {
        this.unlock();
      }
      if (this.hasHostTone) {
        for (let i = 0;i < notes.length; i++) {
          const n = notes[i];
          const g = Math.max(0.03, Math.min(0.18, n.gain * atten));
          if (n.delay && n.delay > 0) {
            const tid = setTimeout(() => {
              if (!this.disposed && !this.muted && !this.blanked) {
                this._playHostTone(n.f0, n.f1, n.ms, n.wave, g);
              }
            }, n.delay);
            this.pendingTimers.push(tid);
          } else {
            this._playHostTone(n.f0, n.f1, n.ms, n.wave, g);
          }
        }
      }
    }
    _scheduleWebAudioNote(n, baseT, atten) {
      const ctx = this.ctx;
      if (!ctx || !this.masterGain || this.voiceGains.length === 0)
        return;
      const t02 = baseT + (n.delay || 0) * 0.001;
      const dur = Math.max(0.02, n.ms * 0.001);
      const peak = Math.max(0.01, Math.min(0.24, n.gain * 1.25 * atten));
      const env = this.voiceGains[this.voiceCursor & VOICE_POOL_SIZE - 1];
      this.voiceCursor = this.voiceCursor + 1 & 1073741823;
      env.gain.cancelScheduledValues(t02);
      env.gain.setValueAtTime(0.0001, t02);
      env.gain.linearRampToValueAtTime(peak, t02 + Math.min(0.008, dur * 0.25));
      env.gain.exponentialRampToValueAtTime(0.0001, t02 + dur);
      env.gain.setValueAtTime(0, t02 + dur + 0.012);
      const osc = ctx.createOscillator();
      osc.type = n.wave === "triangle" ? "triangle" : "sine";
      osc.frequency.setValueAtTime(Math.max(30, n.f0), t02);
      if (Math.abs(n.f1 - n.f0) > 1) {
        osc.frequency.exponentialRampToValueAtTime(Math.max(30, n.f1), t02 + dur);
      }
      osc.connect(env);
      osc.start(t02);
      osc.stop(t02 + dur + 0.012);
    }
    _playHostTone(f02, f1, durMs, wave, gain) {
      try {
        const p = window.baize.webAudioPlayTone(f02, f1, durMs, wave === "triangle" ? "triangle" : "sine", gain);
        if (p && typeof p.catch === "function")
          p.catch(function() {});
      } catch (_) {}
    }
    shutdown() {
      this.disposed = true;
      for (let i = 0;i < this.pendingTimers.length; i++) {
        clearTimeout(this.pendingTimers[i]);
      }
      this.pendingTimers.length = 0;
      if (typeof window !== "undefined" && window.baize) {
        try {
          if (typeof window.baize.webAudioSetMuted === "function") {
            const p = window.baize.webAudioSetMuted(true);
            if (p && typeof p.catch === "function")
              p.catch(function() {});
          }
          if (typeof window.baize.webAudioSetGain === "function") {
            const p2 = window.baize.webAudioSetGain(0);
            if (p2 && typeof p2.catch === "function")
              p2.catch(function() {});
          }
        } catch (_) {}
      }
      if (this.ctx) {
        try {
          if (this.masterGain) {
            this.masterGain.gain.setValueAtTime(0, this.ctx.currentTime);
          }
          const p = this.ctx.close();
          if (p && typeof p.catch === "function")
            p.catch(function() {});
        } catch (_) {}
        this.ctx = null;
        this.masterGain = null;
        this.voiceGains = [];
      }
    }
  }

  // apps/moba-3d/src/engine/geom_utils.js
  function tagSkinnedPart(geom, hexColor, boneA, weightA = 1, boneB = 0, weightB = 0) {
    const g = geom.index ? geom.toNonIndexed() : geom;
    g.computeVertexNormals();
    const count = g.attributes.position.count;
    const col = new mt(hexColor);
    const colors = new Float32Array(count * 3);
    const skinIndices = new Float32Array(count * 4);
    const skinWeights = new Float32Array(count * 4);
    for (let i = 0;i < count; i++) {
      colors[i * 3] = col.r;
      colors[i * 3 + 1] = col.g;
      colors[i * 3 + 2] = col.b;
      skinIndices[i * 4] = boneA;
      skinIndices[i * 4 + 1] = boneB;
      skinIndices[i * 4 + 2] = 0;
      skinIndices[i * 4 + 3] = 0;
      skinWeights[i * 4] = weightA;
      skinWeights[i * 4 + 1] = weightB;
      skinWeights[i * 4 + 2] = 0;
      skinWeights[i * 4 + 3] = 0;
    }
    g.setAttribute("color", new ie(colors, 3));
    g.setAttribute("skinIndex", new _t(skinIndices, 4));
    g.setAttribute("skinWeight", new _t(skinWeights, 4));
    return g;
  }
  function tagColoredPart(geom, hexColor) {
    const g = geom.index ? geom.toNonIndexed() : geom;
    g.computeVertexNormals();
    const count = g.attributes.position.count;
    const col = new mt(hexColor);
    const colors = new Float32Array(count * 3);
    for (let i = 0;i < count; i++) {
      colors[i * 3] = col.r;
      colors[i * 3 + 1] = col.g;
      colors[i * 3 + 2] = col.b;
    }
    g.setAttribute("color", new ie(colors, 3));
    return g;
  }
  function mergeGeometries(geoms) {
    const nonIndexed = geoms.map((g) => g.index ? g.toNonIndexed() : g);
    let totalVerts = 0;
    let hasColor = true;
    let hasUv = true;
    let hasSkin = true;
    for (let i = 0;i < nonIndexed.length; i++) {
      const g = nonIndexed[i];
      if (!g.attributes.normal)
        g.computeVertexNormals();
      totalVerts += g.attributes.position.count;
      if (!g.attributes.color)
        hasColor = false;
      if (!g.attributes.uv)
        hasUv = false;
      if (!g.attributes.skinIndex || !g.attributes.skinWeight)
        hasSkin = false;
    }
    const posOut = new Float32Array(totalVerts * 3);
    const normOut = new Float32Array(totalVerts * 3);
    const uvOut = hasUv ? new Float32Array(totalVerts * 2) : null;
    const colOut = hasColor ? new Float32Array(totalVerts * 3) : null;
    const skinIdxOut = hasSkin ? new Float32Array(totalVerts * 4) : null;
    const skinWgtOut = hasSkin ? new Float32Array(totalVerts * 4) : null;
    let vOffset = 0;
    for (let i = 0;i < nonIndexed.length; i++) {
      const g = nonIndexed[i];
      const cnt = g.attributes.position.count;
      posOut.set(g.attributes.position.array, vOffset * 3);
      normOut.set(g.attributes.normal.array, vOffset * 3);
      if (uvOut)
        uvOut.set(g.attributes.uv.array, vOffset * 2);
      if (colOut)
        colOut.set(g.attributes.color.array, vOffset * 3);
      if (skinIdxOut)
        skinIdxOut.set(g.attributes.skinIndex.array, vOffset * 4);
      if (skinWgtOut)
        skinWgtOut.set(g.attributes.skinWeight.array, vOffset * 4);
      vOffset += cnt;
    }
    const out = new qt;
    out.setAttribute("position", new ie(posOut, 3));
    out.setAttribute("normal", new ie(normOut, 3));
    if (uvOut)
      out.setAttribute("uv", new ie(uvOut, 2));
    if (colOut)
      out.setAttribute("color", new ie(colOut, 3));
    if (skinIdxOut)
      out.setAttribute("skinIndex", new _t(skinIdxOut, 4));
    if (skinWgtOut)
      out.setAttribute("skinWeight", new _t(skinWgtOut, 4));
    out.computeBoundingSphere();
    return out;
  }

  // apps/moba-3d/src/engine/shaders.js
  var HOK_LIGHTING_GLSL = `
  const vec3 HOK_SUN_DIR = vec3(-0.37139, 0.78293, 0.49887);
  const vec3 HOK_SUN_COL = vec3(1.16, 1.05, 0.88);
  const vec3 HOK_RIM_DIR = vec3(0.61885, 0.44204, -0.64940);
  const vec3 HOK_RIM_COL = vec3(0.24, 0.76, 1.00);
  const vec3 HOK_SKY_AMB = vec3(0.38, 0.58, 0.76);
  const vec3 HOK_GND_AMB = vec3(0.13, 0.23, 0.18);
  const vec3 HOK_FOG_COL = vec3(0.055, 0.114, 0.188);
  const float HOK_FOG_DENSITY_SQ = 0.00003364;

  vec3 hokShadeSurface(vec3 albedo, vec3 worldPos, vec3 n, vec3 emissive, float specPow, float specStr) {
    vec3 toCam = cameraPosition - worldPos;
    float camDist2 = max(dot(toCam, toCam), 0.0001);
    float invCamDist = inversesqrt(camDist2);
    vec3 viewDir = toCam * invCamDist;

    float rawNdl = dot(n, HOK_SUN_DIR);
    float ndl = max(rawNdl, 0.0);
    // Stylized soft wrap diffuse keeps armored creases readable without harsh black crush
    float wrapDiff = max(rawNdl * 0.82 + 0.18, 0.0);
    vec3 hemi = mix(HOK_GND_AMB, HOK_SKY_AMB, n.y * 0.5 + 0.5);

    // Zero-SFU rational Schlick specular + pure-FMA Fresnel (eliminates 3 transcendental ops/pixel on Adreno 620)
    vec3 halfV = normalize(HOK_SUN_DIR + viewDir);
    float nh = max(dot(n, halfV), 0.0);
    float nh2 = nh * nh;
    float halfPow = max(specPow * 0.5, 1.0);
    float spec = (nh2 / (halfPow - (halfPow - 1.0) * nh2)) * specStr * (0.35 + 0.65 * ndl);

    float rimFace = max(dot(n, HOK_RIM_DIR), 0.0);
    float omv = 1.0 - max(dot(n, viewDir), 0.0);
    float fresnel = (omv * omv) * (0.55 + 0.45 * omv);
    vec3 rim = HOK_RIM_COL * (rimFace * 0.26 + fresnel * 0.18);

    // Warm golden central river lantern glow around (0, 3.6, 0) — early distance-squared cull skips 85% of map
    vec3 lantern = vec3(0.0);
    vec3 lVec = vec3(0.0, 3.6, 0.0) - worldPos;
    float lDist2 = dot(lVec, lVec);
    if (lDist2 < 676.0) {
      float invLDist = inversesqrt(max(lDist2, 0.0001));
      float lAtten = 1.0 - (lDist2 * invLDist) * 0.03846;
      lantern = vec3(1.0, 0.68, 0.26) * (lAtten * lAtten * 0.42 * max(dot(n, lVec * invLDist), 0.0));
    }

    vec3 lit = albedo * (hemi + HOK_SUN_COL * wrapDiff + lantern) + rim * (0.35 + 0.65 * albedo) + vec3(1.0, 0.96, 0.86) * spec + emissive;

    // Stylized filmic shoulder + crisp MOBA color vibrancy
    lit = (lit * (2.35 * lit + 0.06)) / (lit * (2.15 * lit + 1.42) + 0.12);

    // Rational Padé distance fog (zero SFU exp2)
    float fogArg2 = camDist2 * HOK_FOG_DENSITY_SQ;
    float fogFactor = fogArg2 / (1.0 + fogArg2);
    return mix(lit, HOK_FOG_COL, fogFactor);
  }
`;
  function createHokLitMaterial(opts = {}) {
    const baseCol = new mt(opts.color !== undefined ? opts.color : 16777215);
    const emCol = new mt(opts.emissive !== undefined ? opts.emissive : 0);
    if (opts.emissiveIntensity !== undefined) {
      emCol.multiplyScalar(opts.emissiveIntensity);
    }
    const specPower = opts.specPower || 24;
    const specStrength = opts.specStrength !== undefined ? opts.specStrength : 0.24;
    return new tn({
      vertexColors: Boolean(opts.vertexColors),
      transparent: Boolean(opts.transparent),
      depthWrite: opts.depthWrite !== undefined ? opts.depthWrite : true,
      side: opts.side || Hn,
      uniforms: {
        uBaseColor: { value: new w(baseCol.r, baseCol.g, baseCol.b) },
        uEmissive: { value: new w(emCol.r, emCol.g, emCol.b) },
        uSpec: { value: new $(specPower, specStrength) }
      },
      vertexShader: `
      varying vec3 vWorldPos;
      varying vec3 vWorldNormal;
      varying vec3 vVertCol;
      void main() {
        vec3 objPos = position;
        vec3 objNormal = normal;
        #ifdef USE_INSTANCING
          objPos = (instanceMatrix * vec4(objPos, 1.0)).xyz;
          objNormal = mat3(instanceMatrix) * objNormal;
        #endif
        vec4 wp = modelMatrix * vec4(objPos, 1.0);
        vWorldPos = wp.xyz;
        vWorldNormal = normalize(mat3(modelMatrix) * objNormal);

        vec3 vc = vec3(1.0);
        #ifdef USE_COLOR
          vc *= color;
        #endif
        #ifdef USE_INSTANCING_COLOR
          vc *= instanceColor;
        #endif
        vVertCol = vc;
        gl_Position = projectionMatrix * viewMatrix * wp;
      }
    `,
      fragmentShader: `
      uniform vec3 uBaseColor;
      uniform vec3 uEmissive;
      uniform vec2 uSpec;
      varying vec3 vWorldPos;
      varying vec3 vWorldNormal;
      varying vec3 vVertCol;
      ${HOK_LIGHTING_GLSL}
      void main() {
        vec3 n = normalize(vWorldNormal);
        vec3 col = hokShadeSurface(uBaseColor * vVertCol, vWorldPos, n, uEmissive, uSpec.x, uSpec.y);
        gl_FragColor = vec4(col, 1.0);
      }
    `
    });
  }
  function createHokRoadMaterial(textures) {
    return new tn({
      uniforms: {
        uAlbedo: { value: textures.stoneAlbedo },
        uNormalMap: { value: textures.stoneNormal },
        uRoughMap: { value: textures.stoneRoughness },
        uRepeat: { value: new $(22, 2.2) }
      },
      vertexShader: `
      varying vec2 vUv;
      varying vec3 vWorldPos;
      void main() {
        vUv = uv;
        vec4 wp = modelMatrix * vec4(position, 1.0);
        vWorldPos = wp.xyz;
        gl_Position = projectionMatrix * viewMatrix * wp;
      }
    `,
      fragmentShader: `
      uniform sampler2D uAlbedo;
      uniform sampler2D uNormalMap;
      uniform sampler2D uRoughMap;
      uniform vec2 uRepeat;
      varying vec2 vUv;
      varying vec3 vWorldPos;
      ${HOK_LIGHTING_GLSL}
      void main() {
        vec2 uvTiled = vUv * uRepeat;
        vec3 albedo = texture2D(uAlbedo, uvTiled).rgb;
        vec3 nmap = texture2D(uNormalMap, uvTiled).xyz * 2.0 - 1.0;
        float rough = texture2D(uRoughMap, uvTiled).r;

        // Analytical road TBN along lane slope -0.15
        const vec3 T = vec3(0.98894, 0.0, -0.14834);
        const vec3 B = vec3(0.14834, 0.0, 0.98894);
        vec3 n = normalize(T * (nmap.x * 1.15) + B * (nmap.y * 1.15) + vec3(0.0, max(0.25, nmap.z), 0.0));

        float specStr = (1.0 - rough * 0.72) * 0.44;
        vec3 col = hokShadeSurface(albedo, vWorldPos, n, vec3(0.0), 28.0, specStr);
        gl_FragColor = vec4(col, 1.0);
      }
    `
    });
  }
  function createHokBushMaterial(bushUniforms) {
    return new tn({
      transparent: true,
      depthWrite: true,
      uniforms: {
        uTime: bushUniforms.uTime,
        uBushAlpha: bushUniforms.uBushAlpha
      },
      vertexShader: `
      attribute float aBushId;
      uniform float uTime;
      uniform vec4 uBushAlpha;
      varying vec3 vWorldPos;
      varying vec3 vWorldNormal;
      varying float vHeightT;
      varying float vBushFade;
      void main() {
        vec3 pos = position;
        float sway = sin(uTime * 2.6 + instanceMatrix[3][0] * 0.7 + instanceMatrix[3][2] * 0.7) * 0.16;
        pos.x += sway * max(0.0, position.y);

        int bid = int(aBushId + 0.5);
        vBushFade = bid == 0 ? uBushAlpha.x : (bid == 1 ? uBushAlpha.y : (bid == 2 ? uBushAlpha.z : uBushAlpha.w));
        vHeightT = clamp(position.y / 1.55, 0.0, 1.0);

        vec4 instPos = instanceMatrix * vec4(pos, 1.0);
        vec4 wp = modelMatrix * instPos;
        vWorldPos = wp.xyz;
        vWorldNormal = normalize(mat3(modelMatrix) * (mat3(instanceMatrix) * normal));
        gl_Position = projectionMatrix * viewMatrix * wp;
      }
    `,
      fragmentShader: `
      varying vec3 vWorldPos;
      varying vec3 vWorldNormal;
      varying float vHeightT;
      varying float vBushFade;
      ${HOK_LIGHTING_GLSL}
      void main() {
        vec3 baseJade = mix(vec3(0.06, 0.34, 0.20), vec3(0.22, 0.78, 0.42), vHeightT);
        vec3 em = vec3(0.03, 0.16, 0.09) * (0.4 + 0.6 * vHeightT);
        vec3 col = hokShadeSurface(baseJade, vWorldPos, normalize(vWorldNormal), em, 18.0, 0.18);
        gl_FragColor = vec4(col, vBushFade);
      }
    `
    });
  }
  function createHokUnifiedHeroMaterial(boneTexture) {
    return new tn({
      vertexColors: true,
      transparent: true,
      depthWrite: true,
      uniforms: {
        uBoneTex: { value: boneTexture }
      },
      vertexShader: `
      attribute float aHeroSlot;
      attribute vec4 skinIndex;
      attribute vec4 skinWeight;
      uniform highp sampler2D uBoneTex;

      varying vec3 vWorldPos;
      varying vec3 vWorldNormal;
      varying vec3 vAlbedo;
      varying float vHitFlash;
      varying float vAlpha;

      mat4 fetchTexMat4(int heroSlot, int colStart) {
        vec4 c0 = texelFetch(uBoneTex, ivec2(colStart,     heroSlot), 0);
        vec4 c1 = texelFetch(uBoneTex, ivec2(colStart + 1, heroSlot), 0);
        vec4 c2 = texelFetch(uBoneTex, ivec2(colStart + 2, heroSlot), 0);
        vec4 c3 = texelFetch(uBoneTex, ivec2(colStart + 3, heroSlot), 0);
        return mat4(c0, c1, c2, c3);
      }

      void main() {
        int heroSlot = int(aHeroSlot + 0.5);
        vec4 meta = texelFetch(uBoneTex, ivec2(68, heroSlot), 0);
        if (meta.z < 0.5) {
          vWorldPos = vec3(0.0);
          vWorldNormal = vec3(0.0, 1.0, 0.0);
          vAlbedo = vec3(0.0);
          vHitFlash = 0.0;
          vAlpha = 0.0;
          gl_Position = vec4(2.0, 2.0, 2.0, 1.0);
          return;
        }

        mat4 skinMat = fetchTexMat4(heroSlot, int(skinIndex.x + 0.5) * 4) * skinWeight.x;
        if (skinWeight.y > 0.001) {
          skinMat += fetchTexMat4(heroSlot, int(skinIndex.y + 0.5) * 4) * skinWeight.y;
        }

        vec3 skinnedPos = (skinMat * vec4(position, 1.0)).xyz;
        vec3 skinnedNorm = mat3(skinMat) * normal;

        mat4 worldMat = fetchTexMat4(heroSlot, 64);
        vec4 wp = worldMat * vec4(skinnedPos, 1.0);
        vWorldPos = wp.xyz;
        vWorldNormal = normalize(mat3(worldMat) * skinnedNorm);

        vAlbedo = color;
        vHitFlash = meta.x;
        vAlpha = meta.y;
        gl_Position = projectionMatrix * viewMatrix * wp;
      }
    `,
      fragmentShader: `
      varying vec3 vWorldPos;
      varying vec3 vWorldNormal;
      varying vec3 vAlbedo;
      varying float vHitFlash;
      varying float vAlpha;
      ${HOK_LIGHTING_GLSL}
      void main() {
        vec3 em = vec3(0.58, 0.28, 0.14) * vHitFlash;
        vec3 col = hokShadeSurface(vAlbedo, vWorldPos, normalize(vWorldNormal), em, 32.0, 0.42);
        gl_FragColor = vec4(col, vAlpha);
      }
    `
    });
  }
  function createHokDualTeamInstancedMaterial(opts = {}) {
    const specPower = opts.specPower || 22;
    const specStrength = opts.specStrength !== undefined ? opts.specStrength : 0.28;
    return new tn({
      vertexColors: true,
      uniforms: {
        uSpec: { value: new $(specPower, specStrength) }
      },
      vertexShader: `
      attribute vec3 aColorRed;
      varying vec3 vWorldPos;
      varying vec3 vWorldNormal;
      varying vec3 vAlbedo;
      void main() {
        float isRed = instanceMatrix[0][3];
        vec3 objPos = mat3(instanceMatrix) * position + instanceMatrix[3].xyz;
        vec3 objNormal = mat3(instanceMatrix) * normal;
        vec4 wp = modelMatrix * vec4(objPos, 1.0);
        vWorldPos = wp.xyz;
        vWorldNormal = normalize(mat3(modelMatrix) * objNormal);
        vAlbedo = mix(color, aColorRed, isRed);
        gl_Position = projectionMatrix * viewMatrix * wp;
      }
    `,
      fragmentShader: `
      uniform vec2 uSpec;
      varying vec3 vWorldPos;
      varying vec3 vWorldNormal;
      varying vec3 vAlbedo;
      ${HOK_LIGHTING_GLSL}
      void main() {
        vec3 col = hokShadeSurface(vAlbedo, vWorldPos, normalize(vWorldNormal), vec3(0.0), uSpec.x, uSpec.y);
        gl_FragColor = vec4(col, 1.0);
      }
    `
    });
  }
  function createHokSpireCrystalMaterial(timeUniform) {
    return new tn({
      vertexColors: true,
      uniforms: {
        uTime: timeUniform
      },
      vertexShader: `
      uniform float uTime;
      varying vec3 vWorldPos;
      varying vec3 vWorldNormal;
      varying vec3 vVertCol;
      void main() {
        float phase = instanceMatrix[0][3];
        float ang = uTime * 1.6 + phase;
        float c = cos(ang);
        float s = sin(ang);
        vec3 rotPos = vec3(position.x * c + position.z * s, position.y, -position.x * s + position.z * c);
        vec3 rotNorm = vec3(normal.x * c + normal.z * s, normal.y, -normal.x * s + normal.z * c);
        vec3 objPos = mat3(instanceMatrix) * rotPos + instanceMatrix[3].xyz;
        objPos.y += sin(uTime * 2.5 + phase) * 0.18;
        vec3 objNormal = mat3(instanceMatrix) * rotNorm;
        vec4 wp = modelMatrix * vec4(objPos, 1.0);
        vWorldPos = wp.xyz;
        vWorldNormal = normalize(mat3(modelMatrix) * objNormal);
        vVertCol = color * instanceColor;
        gl_Position = projectionMatrix * viewMatrix * wp;
      }
    `,
      fragmentShader: `
      varying vec3 vWorldPos;
      varying vec3 vWorldNormal;
      varying vec3 vVertCol;
      ${HOK_LIGHTING_GLSL}
      void main() {
        vec3 col = hokShadeSurface(vVertCol, vWorldPos, normalize(vWorldNormal), vec3(0.12, 0.19, 0.26), 38.0, 0.55);
        gl_FragColor = vec4(col, 1.0);
      }
    `
    });
  }
  function createVfxPackedInstancedMaterial(opts = {}) {
    const hasMap = Boolean(opts.map);
    const uniforms = {
      uOpacity: { value: opts.opacity !== undefined ? opts.opacity : 0.85 }
    };
    if (hasMap) {
      uniforms.uMap = { value: opts.map };
    }
    return new tn({
      transparent: true,
      depthWrite: false,
      blending: opts.blending !== undefined ? opts.blending : tu,
      side: opts.side || Hn,
      uniforms,
      vertexShader: `
      varying vec3 vTint;
      ${hasMap ? "varying vec2 vUv;" : ""}
      void main() {
        vTint = vec3(instanceMatrix[0][3], instanceMatrix[1][3], instanceMatrix[2][3]);
        ${hasMap ? "vUv = uv;" : ""}
        vec3 objPos = mat3(instanceMatrix) * position + instanceMatrix[3].xyz;
        gl_Position = projectionMatrix * viewMatrix * (modelMatrix * vec4(objPos, 1.0));
      }
    `,
      fragmentShader: `
      uniform float uOpacity;
      ${hasMap ? "uniform sampler2D uMap; varying vec2 vUv;" : ""}
      varying vec3 vTint;
      void main() {
        ${hasMap ? "vec4 t = texture2D(uMap, vUv); gl_FragColor = vec4(t.rgb * vTint, t.a * uOpacity);" : "gl_FragColor = vec4(vTint, uOpacity);"}
      }
    `
    });
  }

  // apps/moba-3d/src/engine/arena.js
  var LANE_SLOPE = -0.15;
  var RIVER_SLOPE = 0.28;
  function laneCenterZ(x) {
    return LANE_SLOPE * x;
  }
  function distToLane(x, z) {
    const inv = 1 / Math.hypot(LANE_SLOPE, 1);
    return Math.abs(z - LANE_SLOPE * x) * inv;
  }
  function distToRiver(x, z) {
    const inv = 1 / Math.hypot(1, RIVER_SLOPE);
    return Math.abs(x - RIVER_SLOPE * z) * inv;
  }
  var BUSH_DEFS = [
    { id: 0, x: -6.8, z: -8, radius: 3.35 },
    { id: 1, x: 6.8, z: 8, radius: 3.35 },
    { id: 2, x: -15.6, z: -4.8, radius: 3.1 },
    { id: 3, x: 15.6, z: 4.8, radius: 3.1 }
  ];
  var STRUCTURE_DEFS = [
    { id: "blue_tower", team: 0, kind: "tower", name: "蓝方外塔", x: -22.5, z: laneCenterZ(-22.5), radius: 1.95, range: 11, maxHp: 4200, atk: 245 },
    { id: "blue_crystal", team: 0, kind: "crystal", name: "蓝方水晶", x: -45, z: laneCenterZ(-45), radius: 2.55, range: 10.5, maxHp: 6800, atk: 285 },
    { id: "red_tower", team: 1, kind: "tower", name: "红方外塔", x: 22.5, z: laneCenterZ(22.5), radius: 1.95, range: 11, maxHp: 4200, atk: 245 },
    { id: "red_crystal", team: 1, kind: "crystal", name: "红方水晶", x: 45, z: laneCenterZ(45), radius: 2.55, range: 10.5, maxHp: 6800, atk: 285 }
  ];
  var FOUNTAIN_DEFS = [
    { team: 0, x: -54, z: laneCenterZ(-54), radius: 6 },
    { team: 1, x: 54, z: laneCenterZ(54), radius: 6 }
  ];
  var _mat4 = new Ft;
  var _pos = new w;
  var _quat = new Ue;
  var _scale = new w;
  var _euler = new je;
  var _up = new w(0, 1, 0);
  var _laserDir = new w;

  class CanyonArena {
    constructor(scene, textures) {
      this.scene = scene;
      this.textures = textures;
      this.root = new ii;
      this.scene.add(this.root);
      this.time = 0;
      this.bushes = BUSH_DEFS.map((b) => ({ ...b, allyOccupied: 0 }));
      this.structureVisuals = new Map;
      this.sharedTimeUniform = { value: 0 };
      this._buildTerrain();
      this._buildBaguaCenterArray();
      this._buildStoneRoadBridgesLanternsAndRocks();
      this._buildRiverWater();
      this._buildStealthBushes();
      this._buildStructures();
    }
    terrainHeightAt(x, z) {
      const dLane = distToLane(x, z);
      const dRiver = distToRiver(x, z);
      const roadMask = smoothstep(5.8, 8.6, dLane);
      let h = 0;
      if (dRiver < 8.5) {
        const riverDepth = (1 - smoothstep(4.2, 7.6, dRiver)) * -0.84;
        h += riverDepth * smoothstep(5.2, 7.8, dLane);
      }
      const bushClear = this._minBushDist(x, z);
      const jungleFactor = roadMask * smoothstep(5.8, 9.2, dRiver) * smoothstep(3.2, 5.4, bushClear);
      if (jungleFactor > 0.001) {
        const ridge = 0.55 + 0.45 * Math.sin(x * 0.16 + z * 0.21) + 0.32 * Math.cos(x * 0.29 - z * 0.17);
        const outerWall = smoothstep(15.5, 29, dLane) * 3.6 + smoothstep(54, 64, Math.abs(x)) * 3.2;
        h += jungleFactor * (0.42 * ridge + outerWall);
      }
      return h;
    }
    _minBushDist(x, z) {
      let minD = 999;
      for (let i = 0;i < BUSH_DEFS.length; i++) {
        const b = BUSH_DEFS[i];
        const d = Math.hypot(x - b.x, z - b.z);
        if (d < minD)
          minD = d;
      }
      return minD;
    }
    _buildTerrain() {
      const segX = 48;
      const segZ = 28;
      const geom = new Rs(136, 82, segX, segZ);
      geom.rotateX(-Math.PI / 2);
      const pos = geom.attributes.position;
      const colors = new Float32Array(pos.count * 3);
      const c = new mt;
      for (let i = 0;i < pos.count; i++) {
        const x = pos.getX(i);
        const z = pos.getZ(i);
        const y = this.terrainHeightAt(x, z);
        pos.setY(i, y);
        const dLane = distToLane(x, z);
        const dRiver = distToRiver(x, z);
        if (y < -0.25) {
          c.setRGB(0.08, 0.2, 0.24);
        } else if (y > 1.45) {
          const t = Math.min(1, (y - 1.45) / 3.2);
          c.setRGB(0.16 + t * 0.12, 0.2 + t * 0.1, 0.25 + t * 0.1);
        } else if (dRiver < 8.8 && dLane > 5.8) {
          c.setRGB(0.13, 0.3, 0.25);
        } else {
          const v = 0.5 + 0.5 * Math.sin(x * 0.23) * Math.cos(z * 0.27);
          c.setRGB(0.12 + v * 0.05, 0.31 + v * 0.09, 0.2 + v * 0.05);
        }
        colors[i * 3] = c.r;
        colors[i * 3 + 1] = c.g;
        colors[i * 3 + 2] = c.b;
      }
      geom.setAttribute("color", new ie(colors, 3));
      geom.computeVertexNormals();
      this._terrainGeom = geom;
    }
    _buildStoneRoadBridgesLanternsAndRocks() {
      const segs = 64;
      const halfW = 5.4;
      const positions = [];
      const normals = [];
      const uvs = [];
      const indices = [];
      const lenFactor = Math.hypot(1, LANE_SLOPE);
      const perpX = -LANE_SLOPE / lenFactor;
      const perpZ = 1 / lenFactor;
      for (let i = 0;i <= segs; i++) {
        const t = i / segs;
        const x = -57 + t * 114;
        const z = laneCenterZ(x);
        const archCrown = Math.max(0, 1 - x * x / 68) * 0.16;
        const y = 0.04 + archCrown;
        positions.push(x - perpX * halfW, y, z - perpZ * halfW);
        positions.push(x + perpX * halfW, y, z + perpZ * halfW);
        normals.push(0, 1, 0, 0, 1, 0);
        uvs.push(t, 0, t, 1);
        if (i < segs) {
          const a = i * 2;
          const b = a + 1;
          const c = a + 2;
          const d = a + 3;
          indices.push(a, b, c, b, d, c);
        }
      }
      const roadGeom = new qt;
      roadGeom.setAttribute("position", new _t(positions, 3));
      roadGeom.setAttribute("normal", new _t(normals, 3));
      roadGeom.setAttribute("uv", new _t(uvs, 2));
      roadGeom.setIndex(indices);
      const roadMat = createHokRoadMaterial(this.textures);
      const roadMesh = new _e(roadGeom, roadMat);
      roadMesh.matrixAutoUpdate = false;
      roadMesh.updateMatrix();
      this.root.add(roadMesh);
      const staticStoneParts = this._terrainGeom ? [this._terrainGeom] : [];
      const pushStone = (g, hex) => {
        staticStoneParts.push(tagColoredPart(g, hex));
      };
      const laneAngle = -Math.atan2(LANE_SLOPE, 1);
      const bridgeHex = 7307154;
      const curbSegments = [
        [-48, -28],
        [-18, -8.5],
        [8.5, 18],
        [28, 48]
      ];
      for (let s34 = 0;s34 < curbSegments.length; s34++) {
        const [x02, x1] = curbSegments[s34];
        const cx2 = (x02 + x1) * 0.5;
        const cz = laneCenterZ(cx2);
        const segLen = Math.hypot(x1 - x02, laneCenterZ(x1) - laneCenterZ(x02));
        for (const side of [-1, 1]) {
          const g = new Ni(segLen, 0.34, 0.55);
          g.rotateY(laneAngle);
          g.translate(cx2 + perpX * side * (halfW + 0.25), 0.17, cz + perpZ * side * (halfW + 0.25));
          pushStone(g, bridgeHex);
        }
      }
      for (const side of [-1, 1]) {
        const bxOff = perpX * side * (halfW + 0.35);
        const bzOff = perpZ * side * (halfW + 0.35);
        const archSegs = 8;
        for (let k = 0;k < archSegs; k++) {
          const u02 = -7.8 + k / archSegs * 15.6;
          const u1 = -7.8 + (k + 1) / archSegs * 15.6;
          const um = (u02 + u1) * 0.5;
          const crown = Math.max(0, 1 - um * um / 68) * 0.22;
          const beam = new Ni(15.6 / archSegs * 1.04, 0.62, 0.52);
          beam.rotateY(laneAngle);
          beam.translate(um + bxOff, 0.42 + crown, laneCenterZ(um) + bzOff);
          pushStone(beam, bridgeHex);
        }
        for (const px2 of [-7.6, -3.8, 0, 3.8, 7.6]) {
          const crown = Math.max(0, 1 - px2 * px2 / 68) * 0.22;
          const post = new Ni(0.68, 1.85, 0.72);
          post.rotateY(laneAngle);
          post.translate(px2 + bxOff, 0.05 + crown, laneCenterZ(px2) + bzOff);
          pushStone(post, bridgeHex);
          const cap = new Rr(0.36, 0);
          cap.translate(px2 + bxOff, 1.08 + crown, laneCenterZ(px2) + bzOff);
          pushStone(cap, 14201962);
        }
      }
      for (let i = 0;i < FOUNTAIN_DEFS.length; i++) {
        const f = FOUNTAIN_DEFS[i];
        const base = new vr(5.8, 6.4, 0.36, 12);
        base.translate(f.x, 0.18, f.z);
        pushStone(base, bridgeHex);
        const inner = new vr(4.3, 4.6, 0.5, 12);
        inner.translate(f.x, 0.26, f.z);
        pushStone(inner, bridgeHex);
        const ringG = new bo(3.5, 4.25, 28);
        ringG.rotateX(-Math.PI / 2);
        ringG.translate(f.x, 0.53, f.z);
        pushStone(ringG, f.team === 0 ? 3718648 : 16007006);
      }
      const lanternSpots = [
        [-9.2, laneCenterZ(-9.2) - 6.3],
        [-9.2, laneCenterZ(-9.2) + 6.3],
        [9.2, laneCenterZ(9.2) - 6.3],
        [9.2, laneCenterZ(9.2) + 6.3],
        [-25.5, laneCenterZ(-25.5) - 6.4],
        [-25.5, laneCenterZ(-25.5) + 6.4],
        [25.5, laneCenterZ(25.5) - 6.4],
        [25.5, laneCenterZ(25.5) + 6.4],
        [-41.5, laneCenterZ(-41.5) - 6.6],
        [41.5, laneCenterZ(41.5) + 6.6]
      ];
      const lPed = new vr(0.32, 0.46, 0.55, 6);
      lPed.translate(0, 0.275, 0);
      const lPole = new vr(0.14, 0.17, 1.45, 6);
      lPole.translate(0, 1.25, 0);
      const lTray = new vr(0.46, 0.26, 0.18, 6);
      lTray.translate(0, 1.98, 0);
      const lRoof = new yr(0.68, 0.52, 6);
      lRoof.translate(0, 2.86, 0);
      const lanternProto = mergeGeometries([
        tagColoredPart(lPed, 6122365),
        tagColoredPart(lPole, 6122365),
        tagColoredPart(lTray, 7307154),
        tagColoredPart(lRoof, 4937832)
      ]);
      const flameProto = new Rr(0.28, 1);
      for (let i = 0;i < lanternSpots.length; i++) {
        const [lx2, lz] = lanternSpots[i];
        const ly2 = Math.max(0, this.terrainHeightAt(lx2, lz));
        const lg2 = lanternProto.clone();
        lg2.translate(lx2, ly2, lz);
        staticStoneParts.push(lg2);
        const fg = flameProto.clone();
        fg.translate(lx2, ly2 + 2.34, lz);
        pushStone(fg, 16770168);
      }
      const rockProto = new uo(1, 0);
      const rockCount = 44;
      for (let i = 0;i < rockCount; i++) {
        const side = i % 2 === 0 ? 1 : -1;
        const t = Math.floor(i / 2) / (rockCount / 2);
        const rx2 = -56 + t * 112 + Math.sin(i * 3.7) * 2.4;
        const distOut = 15.5 + i % 5 * 3.2;
        const rz = laneCenterZ(rx2) + side * distOut;
        if (distToRiver(rx2, rz) < 6.5)
          continue;
        const ry2 = this.terrainHeightAt(rx2, rz);
        _pos.set(rx2, ry2 + 0.6, rz);
        _euler.set(i * 0.7, i * 1.3, i * 0.4);
        _quat.setFromEuler(_euler);
        const sx2 = 1.6 + i % 4 * 0.75;
        const sy2 = 1.2 + i % 3 * 0.95;
        const sz = 1.5 + (i + 1) % 4 * 0.65;
        _scale.set(sx2, sy2, sz);
        _mat4.compose(_pos, _quat, _scale);
        const rg2 = rockProto.clone();
        rg2.applyMatrix4(_mat4);
        pushStone(rg2, i % 3 === 0 ? 4478568 : 3688794);
      }
      const mergedStone = mergeGeometries(staticStoneParts);
      this._terrainGeom = null;
      const stoneMat = createHokLitMaterial({
        vertexColors: true,
        specPower: 22,
        specStrength: 0.2
      });
      const stoneMesh = new _e(mergedStone, stoneMat);
      stoneMesh.matrixAutoUpdate = false;
      stoneMesh.updateMatrix();
      this.root.add(stoneMesh);
    }
    _buildBaguaCenterArray() {
      const geom = new ho(5.1, 48);
      geom.rotateX(-Math.PI / 2);
      this.baguaUniforms = {
        uTime: this.sharedTimeUniform,
        uTex: { value: this.textures.baguaTex }
      };
      const mat = new tn({
        uniforms: this.baguaUniforms,
        transparent: true,
        depthWrite: false,
        blending: tu,
        vertexShader: `
        varying vec2 vUv;
        void main() {
          vUv = uv;
          gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0);
        }
      `,
        fragmentShader: `
        uniform float uTime;
        uniform sampler2D uTex;
        varying vec2 vUv;
        void main() {
          vec2 p = vUv - 0.5;
          float r = length(p) * 2.0;
          float ang = uTime * 0.18;
          float c = cos(ang);
          float s = sin(ang);
          vec2 rotUv = vec2(p.x * c - p.y * s, p.x * s + p.y * c) + 0.5;
          vec4 tex = texture2D(uTex, rotUv);
          float pulse = 0.74 + 0.26 * sin(uTime * 2.4 - r * 3.5);
          float waveRing = smoothstep(0.05, 0.0, abs(r - fract(uTime * 0.28)));
          vec3 col = tex.rgb * (1.08 * pulse) + vec3(0.22, 0.85, 1.0) * waveRing * 0.35;
          float alpha = clamp(tex.a * pulse + waveRing * 0.28, 0.0, 0.92) * smoothstep(1.02, 0.88, r);
          gl_FragColor = vec4(col, alpha);
        }
      `
      });
      const mesh = new _e(geom, mat);
      mesh.position.set(0, 0.23, 0);
      mesh.renderOrder = 1;
      mesh.matrixAutoUpdate = false;
      mesh.updateMatrix();
      this.root.add(mesh);
    }
    _buildRiverWater() {
      const riverAngle = Math.atan2(RIVER_SLOPE, 1);
      const riverGeom = new Rs(14.6, 86, 10, 24);
      riverGeom.rotateX(-Math.PI / 2);
      riverGeom.rotateY(riverAngle);
      this.waterUniforms = {
        uTime: this.sharedTimeUniform,
        uSunDir: { value: new w(-0.42, 0.78, 0.46).normalize() }
      };
      const waterMat = new tn({
        uniforms: this.waterUniforms,
        transparent: true,
        depthWrite: false,
        vertexShader: `
        uniform float uTime;
        varying vec2 vUv;
        varying vec3 vWorldPos;
        void main() {
          vUv = uv;
          vec3 pos = position;
          float ripple = sin(pos.z * 0.75 + uTime * 2.4) * 0.035 + cos(pos.x * 1.1 - uTime * 1.9) * 0.025;
          pos.y += ripple;
          vec4 wp = modelMatrix * vec4(pos, 1.0);
          vWorldPos = wp.xyz;
          gl_Position = projectionMatrix * viewMatrix * wp;
        }
      `,
        fragmentShader: `
        uniform float uTime;
        uniform vec3 uSunDir;
        varying vec2 vUv;
        varying vec3 vWorldPos;

        float wavePattern(vec2 p) {
          float a = sin(p.x * 2.4 + p.y * 1.7 + uTime * 2.1);
          float b = sin(p.x * 3.9 - p.y * 2.8 - uTime * 1.6);
          float c = cos((p.x + p.y) * 5.1 + uTime * 2.8);
          return (a + b * 0.7 + c * 0.45) / 2.15;
        }

        void main() {
          vec2 flowUv = vec2(vUv.x * 4.0, vUv.y * 18.0 - uTime * 0.55);
          float w1 = wavePattern(flowUv);
          float w2 = wavePattern(flowUv * 1.8 + vec2(2.3, uTime * 0.35));

          vec3 n = normalize(vec3((w1 - w2) * 0.24, 1.0, (w1 + w2) * 0.24));
          vec3 viewDir = normalize(cameraPosition - vWorldPos);
          vec3 halfVec = normalize(uSunDir + viewDir);
          float nh = max(dot(n, halfVec), 0.0);
          float nh2 = nh * nh;
          float spec = nh2 / (21.0 - 20.0 * nh2);
          float omv = 1.0 - max(dot(n, viewDir), 0.0);
          float fresnel = (omv * omv) * (0.45 + 0.55 * omv);

          float bankDist = min(vUv.x, 1.0 - vUv.x);
          float bridgeDist = abs(vWorldPos.z + 0.15 * vWorldPos.x);
          float shoreFoam = smoothstep(0.14, 0.02, bankDist + w1 * 0.025);
          float pierFoam = smoothstep(6.9, 5.5, bridgeDist) * (0.55 + 0.45 * sin(uTime * 3.4 + vUv.x * 18.0));
          float caustic = smoothstep(0.42, 0.88, w1 * 0.5 + w2 * 0.5 + 0.45);

          vec3 deepCol = vec3(0.04, 0.24, 0.36);
          vec3 shallowCol = vec3(0.11, 0.56, 0.64);
          vec3 baseCol = mix(shallowCol, deepCol, smoothstep(0.04, 0.34, bankDist));
          baseCol += vec3(0.16, 0.68, 0.78) * caustic * 0.22;
          baseCol = mix(baseCol, vec3(0.45, 0.82, 0.96), fresnel * 0.32);
          baseCol += vec3(1.0, 0.95, 0.82) * spec * 0.78;

          float foam = clamp(shoreFoam * 0.78 + pierFoam * 0.55, 0.0, 1.0);
          vec3 finalCol = mix(baseCol, vec3(0.84, 0.97, 1.0), foam);
          finalCol = (finalCol * (2.35 * finalCol + 0.06)) / (finalCol * (2.15 * finalCol + 1.42) + 0.12);
          float alpha = clamp(0.76 + foam * 0.20 - smoothstep(0.03, 0.0, bankDist) * 0.5, 0.0, 0.94);

          gl_FragColor = vec4(finalCol, alpha);
        }
      `
      });
      const water = new _e(riverGeom, waterMat);
      water.position.y = -0.26;
      water.renderOrder = 1;
      water.matrixAutoUpdate = false;
      water.updateMatrix();
      this.root.add(water);
    }
    _buildStealthBushes() {
      const bladeParts = [];
      for (let b = 0;b < 3; b++) {
        const g = new yr(0.24, 1.55, 4, 1);
        g.translate(0, 0.77, 0);
        g.rotateZ((b - 1) * 0.24);
        g.rotateY(b * Math.PI * 2 / 3);
        bladeParts.push(g);
      }
      const tuftGeom = mergeGeometries(bladeParts);
      const tuftsPerBush = 22;
      const totalTufts = BUSH_DEFS.length * tuftsPerBush;
      const bushIds = new Float32Array(totalTufts);
      this.bushUniforms = {
        uTime: this.sharedTimeUniform,
        uBushAlpha: { value: new te(1, 1, 1, 1) }
      };
      const bushMat = createHokBushMaterial(this.bushUniforms);
      const bushMesh = new eo(tuftGeom, bushMat, totalTufts);
      bushMesh.frustumCulled = false;
      bushMesh.renderOrder = 4;
      let idx = 0;
      for (let b = 0;b < BUSH_DEFS.length; b++) {
        const def = BUSH_DEFS[b];
        for (let k = 0;k < tuftsPerBush; k++) {
          const r = Math.sqrt((k + 0.5) / tuftsPerBush) * (def.radius - 0.35);
          const theta = k * 2.399963;
          const gx2 = def.x + Math.cos(theta) * r;
          const gz = def.z + Math.sin(theta) * r;
          const gy2 = Math.max(-0.05, this.terrainHeightAt(gx2, gz));
          _pos.set(gx2, gy2, gz);
          _euler.set(0, theta * 1.7, 0);
          _quat.setFromEuler(_euler);
          const hScale = 0.88 + (1 - r / def.radius) * 0.42;
          _scale.set(0.95 + k % 3 * 0.14, hScale, 0.95 + k % 3 * 0.14);
          _mat4.compose(_pos, _quat, _scale);
          bushMesh.setMatrixAt(idx, _mat4);
          bushIds[idx] = b;
          idx++;
        }
      }
      tuftGeom.setAttribute("aBushId", new ai(bushIds, 1));
      bushMesh.instanceMatrix.needsUpdate = true;
      bushMesh.matrixAutoUpdate = false;
      bushMesh.updateMatrix();
      this.root.add(bushMesh);
    }
    _buildStructures() {
      const towerParts = [];
      const tBase = new vr(1.75, 2.15, 0.75, 8);
      tBase.translate(0, 0.375, 0);
      const tMid = new vr(1.15, 1.55, 2.15, 8);
      tMid.translate(0, 1.82, 0);
      const tCrown = new vr(1.52, 1.05, 0.55, 8);
      tCrown.translate(0, 3.15, 0);
      towerParts.push(tBase, tMid, tCrown);
      for (let p = 0;p < 4; p++) {
        const ang = p * Math.PI / 2 + Math.PI / 4;
        const fin = new Ni(0.32, 1.45, 0.55);
        fin.rotateY(-ang);
        fin.translate(Math.cos(ang) * 1.28, 3.72, Math.sin(ang) * 1.28);
        towerParts.push(fin);
      }
      const towerGeom = mergeGeometries(towerParts);
      const crystalBodyParts = [];
      const altar1 = new vr(2.55, 2.95, 0.6, 8);
      altar1.translate(0, 0.3, 0);
      const altar2 = new vr(1.9, 2.25, 0.65, 8);
      altar2.translate(0, 0.92, 0);
      crystalBodyParts.push(altar1, altar2);
      for (let p = 0;p < 6; p++) {
        const ang = p * Math.PI / 3;
        const claw = new yr(0.32, 2.1, 5);
        claw.rotateZ(-0.26);
        claw.rotateY(-ang);
        claw.translate(Math.cos(ang) * 1.88, 2, Math.sin(ang) * 1.88);
        crystalBodyParts.push(claw);
      }
      const crystalBodyGeom = mergeGeometries(crystalBodyParts);
      const bodyMat = createHokLitMaterial({
        color: 16777215,
        specPower: 28,
        specStrength: 0.3
      });
      this.towerBodyMesh = new eo(towerGeom, bodyMat, 4);
      this.towerBodyMesh.frustumCulled = false;
      this.towerBodyMesh.instanceColor = new ai(new Float32Array(4 * 3), 3);
      this.root.add(this.towerBodyMesh);
      this.crystalBodyMesh = new eo(crystalBodyGeom, bodyMat, 2);
      this.crystalBodyMesh.frustumCulled = false;
      this.crystalBodyMesh.instanceColor = new ai(new Float32Array(2 * 3), 3);
      this.root.add(this.crystalBodyMesh);
      const crysG = tagColoredPart(new Rr(0.82, 0), 16777215);
      crysG.scale(0.78, 1.42, 0.78);
      const haloG = tagColoredPart(new Ao(0.82 * 1.28, 0.07, 6, 18), 16770716);
      haloG.rotateX(Math.PI / 2 + 0.22);
      const spireGeom = mergeGeometries([crysG, haloG]);
      const spireMat = createHokSpireCrystalMaterial(this.sharedTimeUniform);
      this.spireCrystalMesh = new eo(spireGeom, spireMat, 6);
      this.spireCrystalMesh.frustumCulled = false;
      this.spireCrystalMesh.instanceColor = new ai(new Float32Array(6 * 3), 3);
      this.spireCrystalMesh.matrixAutoUpdate = false;
      this.spireCrystalMesh.updateMatrix();
      this.root.add(this.spireCrystalMesh);
      const laserGeom = new vr(0.08, 0.12, 1, 6, 1, true);
      laserGeom.translate(0, 0.5, 0);
      const laserMat = createVfxPackedInstancedMaterial({
        opacity: 0.84,
        blending: tu
      });
      this.laserMesh = new eo(laserGeom, laserMat, 6);
      this.laserMesh.count = 0;
      this.laserMesh.frustumCulled = false;
      this.laserMesh.renderOrder = 5;
      this.laserMesh.matrixAutoUpdate = false;
      this.laserMesh.updateMatrix();
      this.root.add(this.laserMesh);
      this._bodyStateKey = "";
      this._structColTmp = new mt;
      let tIdx = 0;
      let cIdx = 0;
      for (let i = 0;i < STRUCTURE_DEFS.length; i++) {
        const def = STRUCTURE_DEFS[i];
        const isBlue = def.team === 0;
        const spireHeight = def.kind === "crystal" ? 3.25 : 4.45;
        _pos.set(def.x, 0, def.z);
        _quat.identity();
        _scale.set(1, 1, 1);
        _mat4.compose(_pos, _quat, _scale);
        this._structColTmp.setHex(isBlue ? 6058634 : 7560038);
        if (def.kind === "tower") {
          this.towerBodyMesh.setMatrixAt(tIdx, _mat4);
          this.towerBodyMesh.setColorAt(tIdx, this._structColTmp);
          tIdx++;
        } else {
          this.crystalBodyMesh.setMatrixAt(cIdx, _mat4);
          this.crystalBodyMesh.setColorAt(cIdx, this._structColTmp);
          cIdx++;
        }
        this.structureVisuals.set(def.id, { def, spireHeight });
      }
      this.towerBodyMesh.count = tIdx;
      this.towerBodyMesh.instanceMatrix.needsUpdate = true;
      this.towerBodyMesh.instanceColor.needsUpdate = true;
      this.crystalBodyMesh.count = cIdx;
      this.crystalBodyMesh.instanceMatrix.needsUpdate = true;
      this.crystalBodyMesh.instanceColor.needsUpdate = true;
    }
    getStructureInstancedMeshes() {
      return [
        this.towerBodyMesh,
        this.crystalBodyMesh,
        this.spireCrystalMesh,
        this.laserMesh
      ];
    }
    findBushAt(x, z) {
      for (let i = 0;i < this.bushes.length; i++) {
        const b = this.bushes[i];
        const dx2 = x - b.x;
        const dz = z - b.z;
        if (dx2 * dx2 + dz * dz <= b.radius * b.radius) {
          return b.id;
        }
      }
      return -1;
    }
    update(dt, structuresState, playerTeam, focusX = 0, focusZ = 0) {
      this.time += dt;
      this.sharedTimeUniform.value = this.time;
      const ba = this.bushUniforms.uBushAlpha.value;
      ba.x += ((this.bushes[0].allyOccupied ? 0.46 : 1) - ba.x) * 0.18;
      ba.y += ((this.bushes[1].allyOccupied ? 0.46 : 1) - ba.y) * 0.18;
      ba.z += ((this.bushes[2].allyOccupied ? 0.46 : 1) - ba.z) * 0.18;
      ba.w += ((this.bushes[3].allyOccupied ? 0.46 : 1) - ba.w) * 0.18;
      if (!structuresState)
        return;
      let bodyKey = "";
      let tCnt = 0;
      let cCnt = 0;
      let sCnt = 0;
      let lCnt = 0;
      for (let i = 0;i < structuresState.length; i++) {
        const st = structuresState[i];
        const vis = this.structureVisuals.get(st.id);
        if (!vis)
          continue;
        const inView = Math.abs(st.x - focusX) <= 30 && Math.abs(st.z - focusZ) <= 24;
        if (!inView)
          continue;
        const isBlue = st.team === 0;
        bodyKey += st.id + (st.alive ? "1" : "0");
        if (st.alive) {
          const yBob = vis.spireHeight + Math.sin(this.time * 2.5 + i) * 0.18;
          const hasHeroTarget = Boolean(st.lockedTarget && st.lockedTarget.isHero && st.lockedTarget.alive);
          if (st.lockedTarget && st.lockedTarget.alive) {
            const sx2 = st.x;
            const sy2 = yBob;
            const sz = st.z;
            const tx2 = st.lockedTarget.x;
            const ty2 = (st.lockedTarget.airborneY || 0) + 1.35;
            const tz = st.lockedTarget.z;
            _laserDir.set(tx2 - sx2, ty2 - sy2, tz - sz);
            const len = _laserDir.length();
            if (len > 0.1) {
              _laserDir.multiplyScalar(1 / len);
              _pos.set(sx2, sy2, sz);
              _quat.setFromUnitVectors(_up, _laserDir);
              const pulseW = hasHeroTarget ? 1.25 + 0.35 * Math.sin(this.time * 18) : 0.85;
              _scale.set(pulseW, len, pulseW);
              _mat4.compose(_pos, _quat, _scale);
              this._structColTmp.setHex(hasHeroTarget ? 16722474 : isBlue ? 3729663 : 16742473);
              _mat4.elements[3] = this._structColTmp.r;
              _mat4.elements[7] = this._structColTmp.g;
              _mat4.elements[11] = this._structColTmp.b;
              this.laserMesh.setMatrixAt(lCnt, _mat4);
              lCnt++;
            }
          }
        }
      }
      if (bodyKey !== this._bodyStateKey) {
        this._bodyStateKey = bodyKey;
        for (let i = 0;i < structuresState.length; i++) {
          const st = structuresState[i];
          const vis = this.structureVisuals.get(st.id);
          const inView = Math.abs(st.x - focusX) <= 30 && Math.abs(st.z - focusZ) <= 24;
          if (!inView || !vis)
            continue;
          const isBlue = st.team === 0;
          _pos.set(st.x, 0, st.z);
          _quat.identity();
          _scale.set(1, st.alive ? 1 : 0.35, 1);
          _mat4.compose(_pos, _quat, _scale);
          this._structColTmp.setHex(isBlue ? 6058634 : 7560038);
          if (st.kind === "tower") {
            this.towerBodyMesh.setMatrixAt(tCnt, _mat4);
            this.towerBodyMesh.setColorAt(tCnt, this._structColTmp);
            tCnt++;
          } else {
            this.crystalBodyMesh.setMatrixAt(cCnt, _mat4);
            this.crystalBodyMesh.setColorAt(cCnt, this._structColTmp);
            cCnt++;
          }
          if (st.alive) {
            const sc2 = st.kind === "crystal" ? 1.56 : 1;
            _pos.set(st.x, vis.spireHeight, st.z);
            _quat.identity();
            _scale.setScalar(sc2);
            _mat4.compose(_pos, _quat, _scale);
            _mat4.elements[3] = i;
            this.spireCrystalMesh.setMatrixAt(sCnt, _mat4);
            this._structColTmp.setHex(isBlue ? 2282478 : 16007006);
            this.spireCrystalMesh.setColorAt(sCnt, this._structColTmp);
            sCnt++;
          }
        }
        this.towerBodyMesh.count = tCnt;
        if (tCnt > 0) {
          this.towerBodyMesh.instanceMatrix.needsUpdate = true;
          this.towerBodyMesh.instanceColor.needsUpdate = true;
        }
        this.crystalBodyMesh.count = cCnt;
        if (cCnt > 0) {
          this.crystalBodyMesh.instanceMatrix.needsUpdate = true;
          this.crystalBodyMesh.instanceColor.needsUpdate = true;
        }
        this.spireCrystalMesh.count = sCnt;
        if (sCnt > 0) {
          this.spireCrystalMesh.instanceMatrix.needsUpdate = true;
          this.spireCrystalMesh.instanceColor.needsUpdate = true;
        }
      }
      this.laserMesh.count = lCnt;
      if (lCnt > 0) {
        this.laserMesh.instanceMatrix.needsUpdate = true;
      }
    }
  }
  function smoothstep(edge0, edge1, x) {
    const t = Math.max(0, Math.min(1, (x - edge0) / (edge1 - edge0)));
    return t * t * (3 - 2 * t);
  }

  // apps/moba-3d/src/engine/renderer.js
  var _rayOrigin = new w;
  var _rayDir = new w;
  var _projVec = new w;

  class MobaRenderer {
    constructor(glCanvas, options = {}) {
      this.canvas = glCanvas;
      this.qualityScale = options.qualityScale || 1;
      this.width = 2340;
      this.height = 1080;
      this.backendType = "webgl2";
      let gl2 = null;
      try {
        gl2 = glCanvas.getContext("webgl2", {
          alpha: false,
          antialias: false,
          depth: true,
          stencil: false,
          powerPreference: "high-performance",
          preserveDrawingBuffer: false
        });
      } catch (_) {
        gl2 = null;
      }
      this.renderer = new Ap({
        canvas: glCanvas,
        context: gl2 || undefined,
        alpha: false,
        antialias: false,
        powerPreference: "high-performance"
      });
      if (!this.renderer.capabilities.isWebGL2) {
        this.backendType = "webgl1";
      }
      this.renderer.outputColorSpace = Xe;
      this.renderer.toneMapping = qn;
      this.renderer.shadowMap.enabled = false;
      this.renderer.info.autoReset = false;
      this.scene = new $a;
      this.scene.background = new mt(726564);
      this.scene.matrixWorldAutoUpdate = false;
      this.camera = new Me(38, 2340 / 1080, 1, 260);
      this.camOffsetX = 0;
      this.camOffsetY = 26;
      this.camOffsetZ = 22;
      this.focusX = -38;
      this.focusZ = 6;
      this.panOffsetX = 0;
      this.panOffsetZ = 0;
      this.panActive = false;
      this.panReleaseTimer = 0;
      this.shakeTime = 0;
      this.shakeDuration = 0.15;
      this.shakeIntensity = 0;
      this._clock = 0;
      this.applyViewportSize();
      this.snapCameraTo(this.focusX, this.focusZ);
    }
    static hasWebGPUSupport() {
      return typeof navigator !== "undefined" && Boolean(navigator.gpu);
    }
    readViewportDimensions() {
      if (typeof window !== "undefined") {
        const iw = window.innerWidth || 0;
        const ih2 = window.innerHeight || 0;
        if (iw >= 320 && ih2 >= 240) {
          return { width: iw, height: ih2 };
        }
        if (window.baize && window.baize.display && window.baize.display.width > 0) {
          return {
            width: window.baize.display.width,
            height: window.baize.display.height
          };
        }
      }
      return { width: 2340, height: 1080 };
    }
    applyViewportSize() {
      const dim = this.readViewportDimensions();
      this.width = Math.max(320, Math.round(dim.width));
      this.height = Math.max(240, Math.round(dim.height));
      this.renderer.setPixelRatio(this.qualityScale);
      this.renderer.setSize(this.width, this.height, false);
      this.camera.aspect = this.width / this.height;
      this.camera.updateProjectionMatrix();
    }
    setQualityScale(scale) {
      this.qualityScale = scale <= 0.8 ? 0.75 : 1;
      this.applyViewportSize();
      return this.qualityScale;
    }
    toggleQuality() {
      return this.setQualityScale(this.qualityScale > 0.9 ? 0.75 : 1);
    }
    snapCameraTo(x, z) {
      this.focusX = x;
      this.focusZ = z;
      this.camera.position.set(x + this.camOffsetX, this.camOffsetY, z + this.camOffsetZ);
      this.camera.lookAt(x, 0, z - 2);
      this.camera.updateMatrixWorld(true);
    }
    triggerShake(intensity = 0.55, duration = 0.15) {
      this.shakeIntensity = Math.max(this.shakeIntensity, intensity);
      this.shakeDuration = Math.max(0.05, duration);
      this.shakeTime = this.shakeDuration;
    }
    beginPan() {
      this.panActive = true;
    }
    addPanDelta(screenDx, screenDz) {
      const worldPerPx = 0.045;
      this.panOffsetX = Math.max(-36, Math.min(36, this.panOffsetX - screenDx * worldPerPx));
      this.panOffsetZ = Math.max(-22, Math.min(22, this.panOffsetZ - screenDz * worldPerPx));
    }
    endPan() {
      this.panActive = false;
      this.panReleaseTimer = 0.4;
    }
    updateCamera(targetX, targetZ, dt) {
      this._clock += dt;
      if (!this.panActive && (Math.abs(this.panOffsetX) > 0.001 || Math.abs(this.panOffsetZ) > 0.001)) {
        const returnAlpha = 1 - Math.exp(-10.5 * dt);
        this.panOffsetX += (0 - this.panOffsetX) * returnAlpha;
        this.panOffsetZ += (0 - this.panOffsetZ) * returnAlpha;
        if (Math.abs(this.panOffsetX) < 0.01)
          this.panOffsetX = 0;
        if (Math.abs(this.panOffsetZ) < 0.01)
          this.panOffsetZ = 0;
      }
      const goalX = Math.max(-54, Math.min(54, targetX + this.panOffsetX));
      const goalZ = Math.max(-26, Math.min(26, targetZ + this.panOffsetZ));
      const followAlpha = 1 - Math.exp(-8 * dt);
      this.focusX += (goalX - this.focusX) * followAlpha;
      this.focusZ += (goalZ - this.focusZ) * followAlpha;
      let shakeX = 0;
      let shakeY = 0;
      let shakeZ = 0;
      if (this.shakeTime > 0) {
        this.shakeTime = Math.max(0, this.shakeTime - dt);
        const decay = this.shakeTime / this.shakeDuration;
        const amp = this.shakeIntensity * decay * decay;
        shakeX = Math.sin(this._clock * 78) * amp;
        shakeY = Math.cos(this._clock * 94) * amp * 0.55;
        shakeZ = Math.sin(this._clock * 65 + 1.3) * amp * 0.75;
        if (this.shakeTime === 0)
          this.shakeIntensity = 0;
      }
      this.camera.position.set(this.focusX + this.camOffsetX + shakeX, this.camOffsetY + shakeY, this.focusZ + this.camOffsetZ + shakeZ);
      this.camera.lookAt(this.focusX + shakeX * 0.35, 0, this.focusZ - 2 + shakeZ * 0.35);
      this.camera.updateMatrixWorld(true);
    }
    worldToScreen(wx2, wy2, wz, out) {
      _projVec.set(wx2, wy2, wz).project(this.camera);
      out.visible = _projVec.z >= -1 && _projVec.z <= 1;
      out.x = (_projVec.x * 0.5 + 0.5) * this.width;
      out.y = (-_projVec.y * 0.5 + 0.5) * this.height;
      return out;
    }
    screenToGround(sx2, sy2, planeY, out) {
      const ndcX = sx2 / this.width * 2 - 1;
      const ndcY = -(sy2 / this.height) * 2 + 1;
      _rayOrigin.setFromMatrixPosition(this.camera.matrixWorld);
      _rayDir.set(ndcX, ndcY, 0.5).unproject(this.camera).sub(_rayOrigin).normalize();
      if (Math.abs(_rayDir.y) < 0.0001) {
        out.x = this.focusX;
        out.z = this.focusZ;
        return out;
      }
      const t = (planeY - _rayOrigin.y) / _rayDir.y;
      out.x = _rayOrigin.x + _rayDir.x * t;
      out.z = _rayOrigin.z + _rayDir.z * t;
      return out;
    }
    renderFrame() {
      this.renderer.info.reset();
      this.renderer.render(this.scene, this.camera);
      return this.renderer.info.render;
    }
  }

  // apps/moba-3d/src/engine/textures.js
  function hash2(x, y) {
    const n = Math.sin(x * 127.1 + y * 311.7) * 43758.5453123;
    return n - Math.floor(n);
  }
  function valueNoise(x, y) {
    const xi = Math.floor(x);
    const yi2 = Math.floor(y);
    const xf2 = x - xi;
    const yf2 = y - yi2;
    const u = xf2 * xf2 * (3 - 2 * xf2);
    const v = yf2 * yf2 * (3 - 2 * yf2);
    const a = hash2(xi, yi2);
    const b = hash2(xi + 1, yi2);
    const c = hash2(xi, yi2 + 1);
    const d = hash2(xi + 1, yi2 + 1);
    return (a * (1 - u) + b * u) * (1 - v) + (c * (1 - u) + d * u) * v;
  }
  function fbm(x, y) {
    return valueNoise(x, y) * 0.55 + valueNoise(x * 2.03, y * 2.03) * 0.28 + valueNoise(x * 4.11, y * 4.11) * 0.17;
  }
  function createArenaTextures() {
    const size = 256;
    const heightField = new Float32Array(size * size);
    const albedoData = new Uint8Array(size * size * 4);
    const normalData = new Uint8Array(size * size * 4);
    const roughData = new Uint8Array(size * size * 4);
    const colsAlongU = 2;
    const rowsAcrossV = 4;
    for (let y = 0;y < size; y++) {
      for (let x = 0;x < size; x++) {
        const u = x / size;
        const v = y / size;
        const edgeDistV = Math.min(v, 1 - v);
        const isGoldTrim = edgeDistV > 0.045 && edgeDistV < 0.085;
        const isCenterInlay = Math.abs(v - 0.5) < 0.028;
        const rowIdx = Math.floor(v * rowsAcrossV);
        const stagger = rowIdx % 2 * 0.5;
        const cu2 = (u * colsAlongU + stagger) % 1;
        const cv2 = v * rowsAcrossV % 1;
        const edgeX = Math.min(cu2, 1 - cu2);
        const edgeY = Math.min(cv2, 1 - cv2);
        const groove = Math.min(edgeX * 1.25, edgeY);
        const bevel = Math.min(1, Math.max(0, (groove - 0.045) / 0.075));
        const tileSeed = hash2(Math.floor(u * colsAlongU + stagger), rowIdx);
        const grain = fbm(u * 12 + tileSeed * 7, v * 12 + tileSeed * 3);
        const micro = valueNoise(u * 36, v * 36);
        const h = isGoldTrim ? 0.92 : bevel * (0.68 + grain * 0.25 + micro * 0.07);
        heightField[y * size + x] = h;
        const idx = (y * size + x) * 4;
        if (isGoldTrim) {
          albedoData[idx] = 196;
          albedoData[idx + 1] = 164;
          albedoData[idx + 2] = 94;
        } else if (isCenterInlay && bevel > 0.25) {
          albedoData[idx] = 74;
          albedoData[idx + 1] = 128;
          albedoData[idx + 2] = 148;
        } else {
          const baseLum = bevel < 0.22 ? 34 : 86 + tileSeed * 22 + grain * 28;
          albedoData[idx] = Math.min(255, Math.round(baseLum * 0.88));
          albedoData[idx + 1] = Math.min(255, Math.round(baseLum * 0.96));
          albedoData[idx + 2] = Math.min(255, Math.round(baseLum * 1.08));
        }
        albedoData[idx + 3] = 255;
        const rough = isGoldTrim ? 95 : bevel < 0.22 ? 238 : Math.round(132 + (1 - grain) * 62);
        roughData[idx] = rough;
        roughData[idx + 1] = rough;
        roughData[idx + 2] = rough;
        roughData[idx + 3] = 255;
      }
    }
    const strength = 3.2;
    for (let y = 0;y < size; y++) {
      const ym = (y - 1 + size) % size;
      const yp2 = (y + 1) % size;
      for (let x = 0;x < size; x++) {
        const xm = (x - 1 + size) % size;
        const xp2 = (x + 1) % size;
        const dx2 = (heightField[y * size + xp2] - heightField[y * size + xm]) * strength;
        const dy2 = (heightField[yp2 * size + x] - heightField[ym * size + x]) * strength;
        let nx2 = -dx2;
        let ny2 = -dy2;
        let nz = 1;
        const inv = 1 / Math.hypot(nx2, ny2, nz);
        nx2 *= inv;
        ny2 *= inv;
        nz *= inv;
        const idx = (y * size + x) * 4;
        normalData[idx] = Math.round((nx2 * 0.5 + 0.5) * 255);
        normalData[idx + 1] = Math.round((ny2 * 0.5 + 0.5) * 255);
        normalData[idx + 2] = Math.round((nz * 0.5 + 0.5) * 255);
        normalData[idx + 3] = 255;
      }
    }
    const stoneAlbedo = new ln(albedoData, size, size, ke);
    stoneAlbedo.wrapS = stoneAlbedo.wrapT = rr;
    stoneAlbedo.repeat.set(14, 1);
    stoneAlbedo.colorSpace = Xe;
    stoneAlbedo.needsUpdate = true;
    const stoneNormal = new ln(normalData, size, size, ke);
    stoneNormal.wrapS = stoneNormal.wrapT = rr;
    stoneNormal.repeat.set(14, 1);
    stoneNormal.needsUpdate = true;
    const stoneRoughness = new ln(roughData, size, size, ke);
    stoneRoughness.wrapS = stoneRoughness.wrapT = rr;
    stoneRoughness.repeat.set(14, 1);
    stoneRoughness.needsUpdate = true;
    const baguaCanvas = document.createElement("canvas");
    baguaCanvas.width = 512;
    baguaCanvas.height = 512;
    const bctx = baguaCanvas.getContext("2d");
    drawBaguaRuneCanvas(bctx, 512);
    const baguaTex = new jc(baguaCanvas);
    baguaTex.colorSpace = Xe;
    baguaTex.needsUpdate = true;
    const glowCanvas = document.createElement("canvas");
    glowCanvas.width = 128;
    glowCanvas.height = 128;
    const gctx = glowCanvas.getContext("2d");
    const grad = gctx.createRadialGradient(64, 64, 2, 64, 64, 62);
    grad.addColorStop(0, "rgba(255,255,255,1)");
    grad.addColorStop(0.32, "rgba(220,245,255,0.75)");
    grad.addColorStop(0.68, "rgba(120,210,255,0.22)");
    grad.addColorStop(1, "rgba(0,0,0,0)");
    gctx.fillStyle = grad;
    gctx.fillRect(0, 0, 128, 128);
    const glowTex = new jc(glowCanvas);
    glowTex.needsUpdate = true;
    return {
      stoneAlbedo,
      stoneNormal,
      stoneRoughness,
      baguaTex,
      glowTex
    };
  }
  function drawBaguaRuneCanvas(ctx, S) {
    const c = S * 0.5;
    ctx.clearRect(0, 0, S, S);
    const bg2 = ctx.createRadialGradient(c, c, S * 0.04, c, c, S * 0.48);
    bg2.addColorStop(0, "rgba(56, 224, 248, 0.22)");
    bg2.addColorStop(0.55, "rgba(232, 194, 106, 0.11)");
    bg2.addColorStop(0.88, "rgba(34, 211, 238, 0.18)");
    bg2.addColorStop(1, "rgba(0, 0, 0, 0)");
    ctx.fillStyle = bg2;
    ctx.beginPath();
    ctx.arc(c, c, S * 0.48, 0, Math.PI * 2);
    ctx.fill();
    ctx.save();
    ctx.translate(c, c);
    const rings = [
      { r: S * 0.46, w: 4.2, col: "#38e8ff" },
      { r: S * 0.43, w: 2, col: "#f2ca74" },
      { r: S * 0.32, w: 3, col: "#f2ca74" },
      { r: S * 0.22, w: 2.4, col: "#38e8ff" },
      { r: S * 0.11, w: 2.2, col: "#f2ca74" }
    ];
    for (let i = 0;i < rings.length; i++) {
      ctx.strokeStyle = rings[i].col;
      ctx.lineWidth = rings[i].w;
      ctx.beginPath();
      ctx.arc(0, 0, rings[i].r, 0, Math.PI * 2);
      ctx.stroke();
    }
    ctx.strokeStyle = "rgba(242, 202, 116, 0.85)";
    ctx.lineWidth = 3;
    ctx.beginPath();
    for (let i = 0;i < 8; i++) {
      const a = i * Math.PI / 4 + Math.PI / 8;
      const x = Math.cos(a) * S * 0.445;
      const y = Math.sin(a) * S * 0.445;
      if (i === 0)
        ctx.moveTo(x, y);
      else
        ctx.lineTo(x, y);
    }
    ctx.closePath();
    ctx.stroke();
    const trigrams = [
      [1, 1, 1],
      [0, 1, 1],
      [1, 0, 1],
      [0, 0, 1],
      [1, 1, 0],
      [0, 1, 0],
      [1, 0, 0],
      [0, 0, 0]
    ];
    for (let i = 0;i < 8; i++) {
      ctx.save();
      ctx.rotate(i * Math.PI / 4);
      const tri = trigrams[i];
      for (let bar = 0;bar < 3; bar++) {
        const y = -S * 0.345 - bar * 13;
        const bw = 46;
        ctx.lineWidth = 5.5;
        ctx.lineCap = "round";
        ctx.strokeStyle = bar === 1 ? "#38e8ff" : "#f5d487";
        if (tri[bar] === 1) {
          ctx.beginPath();
          ctx.moveTo(-bw * 0.5, y);
          ctx.lineTo(bw * 0.5, y);
          ctx.stroke();
        } else {
          ctx.beginPath();
          ctx.moveTo(-bw * 0.5, y);
          ctx.lineTo(-7, y);
          ctx.moveTo(7, y);
          ctx.lineTo(bw * 0.5, y);
          ctx.stroke();
        }
      }
      ctx.strokeStyle = "rgba(56, 232, 255, 0.40)";
      ctx.lineWidth = 1.6;
      ctx.beginPath();
      ctx.moveTo(0, -S * 0.11);
      ctx.lineTo(0, -S * 0.31);
      ctx.stroke();
      ctx.restore();
    }
    ctx.strokeStyle = "rgba(245, 212, 135, 0.80)";
    ctx.lineWidth = 2;
    for (let i = 0;i < 32; i++) {
      const a = i * Math.PI * 2 / 32;
      const r02 = S * 0.225;
      const r1 = i % 4 === 0 ? S * 0.265 : S * 0.245;
      ctx.beginPath();
      ctx.moveTo(Math.cos(a) * r02, Math.sin(a) * r02);
      ctx.lineTo(Math.cos(a) * r1, Math.sin(a) * r1);
      ctx.stroke();
    }
    ctx.strokeStyle = "#38e8ff";
    ctx.lineWidth = 2.8;
    ctx.beginPath();
    for (let i = 0;i < 8; i++) {
      const a = i * Math.PI / 4;
      const rOuter = i % 2 === 0 ? S * 0.105 : S * 0.052;
      const x = Math.cos(a) * rOuter;
      const y = Math.sin(a) * rOuter;
      if (i === 0)
        ctx.moveTo(x, y);
      else
        ctx.lineTo(x, y);
    }
    ctx.closePath();
    ctx.fillStyle = "rgba(245, 212, 135, 0.35)";
    ctx.fill();
    ctx.stroke();
    ctx.restore();
  }

  // apps/moba-3d/src/engine/vfx.js
  var MAX_SLASHES = 18;
  var MAX_CIRCLES = 10;
  var MAX_PILLARS = 18;
  var MAX_GHOSTS = 12;
  var MAX_PARTICLES = 68;
  var MAX_PROJ_VIS = 36;
  var _mat = new Ft;
  var _pos2 = new w;
  var _quat2 = new Ue;
  var _scale2 = new w;
  var _euler2 = new je;
  var _col = new mt;
  function syncInstancedPool(mesh, activeCount) {
    if (activeCount <= 0) {
      if (mesh.count !== 0)
        mesh.count = 0;
      return;
    }
    mesh.count = activeCount;
    const matAttr = mesh.instanceMatrix;
    if (typeof matAttr.clearUpdateRanges === "function") {
      matAttr.clearUpdateRanges();
      matAttr.addUpdateRange(0, activeCount * 16);
    }
    matAttr.needsUpdate = true;
  }
  function packColorIntoMat(mat, col) {
    mat.elements[3] = col.r;
    mat.elements[7] = col.g;
    mat.elements[11] = col.b;
  }

  class VfxSystem {
    constructor(scene, textures) {
      this.scene = scene;
      this.textures = textures;
      this.root = new ii;
      this.scene.add(this.root);
      this._initSlashPool();
      this._initBaguaCirclePool();
      this._initLightPillarPool();
      this._initDashGhostPool();
      this._initParticlePool();
      this._initProjectileVisuals();
      this._initAimIndicators();
    }
    _initSlashPool() {
      const geom = new bo(0.85, 1.55, 20, 1, -Math.PI * 0.62, Math.PI * 1.24);
      geom.rotateX(-Math.PI / 2);
      const mat = createVfxPackedInstancedMaterial({
        opacity: 0.88,
        side: Rn
      });
      this.slashMesh = new eo(geom, mat, MAX_SLASHES);
      this.slashMesh.count = 0;
      this.slashMesh.frustumCulled = false;
      this.slashMesh.renderOrder = 5;
      this.slashMesh.matrixAutoUpdate = false;
      this.slashMesh.updateMatrix();
      this.root.add(this.slashMesh);
      this.slashes = [];
      for (let i = 0;i < MAX_SLASHES; i++) {
        this.slashes.push({
          active: false,
          x: 0,
          y: 0,
          z: 0,
          yaw: 0,
          tilt: 0,
          spin: 0,
          r0: 1,
          r1: 2,
          age: 0,
          dur: 0.25,
          color: 3729663
        });
      }
    }
    _initBaguaCirclePool() {
      const geom = new Rs(2, 2);
      geom.rotateX(-Math.PI / 2);
      const mat = createVfxPackedInstancedMaterial({
        map: this.textures.baguaTex,
        opacity: 0.54
      });
      this.circleMesh = new eo(geom, mat, MAX_CIRCLES);
      this.circleMesh.count = 0;
      this.circleMesh.frustumCulled = false;
      this.circleMesh.renderOrder = 5;
      this.circleMesh.matrixAutoUpdate = false;
      this.circleMesh.updateMatrix();
      this.root.add(this.circleMesh);
      this.circles = [];
      for (let i = 0;i < MAX_CIRCLES; i++) {
        this.circles.push({
          active: false,
          x: 0,
          y: 0.25,
          z: 0,
          radius: 3,
          rot: 0,
          rotSpeed: 2.2,
          age: 0,
          dur: 1,
          color: 3729663
        });
      }
    }
    _initLightPillarPool() {
      const geom = new vr(0.45, 0.72, 1, 9, 1, true);
      geom.translate(0, 0.5, 0);
      const mat = createVfxPackedInstancedMaterial({
        opacity: 0.36,
        side: Rn
      });
      this.pillarMesh = new eo(geom, mat, MAX_PILLARS);
      this.pillarMesh.count = 0;
      this.pillarMesh.frustumCulled = false;
      this.pillarMesh.renderOrder = 5;
      this.pillarMesh.matrixAutoUpdate = false;
      this.pillarMesh.updateMatrix();
      this.root.add(this.pillarMesh);
      this.pillars = [];
      for (let i = 0;i < MAX_PILLARS; i++) {
        this.pillars.push({
          active: false,
          x: 0,
          y: 0,
          z: 0,
          radius: 0.8,
          height: 11,
          delay: 0,
          age: 0,
          dur: 0.45,
          color: 16110727
        });
      }
    }
    _initDashGhostPool() {
      const torso = tagColoredPart(new vr(0.3, 0.22, 0.75, 7), 16777215);
      torso.translate(0, 1.25, 0);
      const head = tagColoredPart(new Rr(0.22, 0), 16777215);
      head.translate(0, 1.85, 0);
      const cape = tagColoredPart(new Ni(0.56, 0.78, 0.06), 16777215);
      cape.rotateX(0.35);
      cape.translate(0, 1.15, -0.25);
      const legs = tagColoredPart(new vr(0.22, 0.14, 0.85, 6), 16777215);
      legs.translate(0, 0.48, 0);
      const ghostGeom = mergeGeometries([torso, head, cape, legs]);
      const mat = createVfxPackedInstancedMaterial({
        opacity: 0.42
      });
      this.ghostMesh = new eo(ghostGeom, mat, MAX_GHOSTS);
      this.ghostMesh.count = 0;
      this.ghostMesh.frustumCulled = false;
      this.ghostMesh.renderOrder = 5;
      this.ghostMesh.matrixAutoUpdate = false;
      this.ghostMesh.updateMatrix();
      this.root.add(this.ghostMesh);
      this.ghosts = [];
      for (let i = 0;i < MAX_GHOSTS; i++) {
        this.ghosts.push({
          active: false,
          x: 0,
          y: 0,
          z: 0,
          yaw: 0,
          scale: 1,
          age: 0,
          dur: 0.34,
          color: 3729663
        });
      }
    }
    _initParticlePool() {
      const geom = new Rr(0.16, 0);
      const mat = createVfxPackedInstancedMaterial({
        opacity: 0.54
      });
      this.particleMesh = new eo(geom, mat, MAX_PARTICLES);
      this.particleMesh.count = 0;
      this.particleMesh.frustumCulled = false;
      this.particleMesh.renderOrder = 5;
      this.particleMesh.matrixAutoUpdate = false;
      this.particleMesh.updateMatrix();
      this.root.add(this.particleMesh);
      this.particles = [];
      for (let i = 0;i < MAX_PARTICLES; i++) {
        this.particles.push({
          active: false,
          x: 0,
          y: 0,
          z: 0,
          vx: 0,
          vy: 0,
          vz: 0,
          gravity: 9.8,
          size: 1,
          age: 0,
          dur: 0.45,
          color: 3729663
        });
      }
      this._particleCursor = 0;
    }
    _initProjectileVisuals() {
      const core = new Rr(0.28, 0);
      core.scale(0.85, 0.72, 2.25);
      const mat = createVfxPackedInstancedMaterial({
        opacity: 0.95
      });
      this.projMesh = new eo(core, mat, MAX_PROJ_VIS);
      this.projMesh.count = 0;
      this.projMesh.frustumCulled = false;
      this.projMesh.renderOrder = 5;
      this.projMesh.matrixAutoUpdate = false;
      this.projMesh.updateMatrix();
      this.root.add(this.projMesh);
    }
    _initAimIndicators() {
      this.aimGroup = new ii;
      this.aimGroup.visible = false;
      this.aimGroup.renderOrder = 5;
      this.root.add(this.aimGroup);
      const rangeGeom = new bo(0.965, 1, 56);
      rangeGeom.rotateX(-Math.PI / 2);
      this.aimRangeMat = new Tn({
        color: 3729663,
        transparent: true,
        opacity: 0.36,
        side: Rn,
        depthWrite: false
      });
      this.aimRangeRing = new _e(rangeGeom, this.aimRangeMat);
      this.aimRangeRing.position.y = 0.25;
      this.aimRangeRing.renderOrder = 5;
      this.aimGroup.add(this.aimRangeRing);
      this.aimArrowGroup = new ii;
      const shaftG = new Rs(0.92, 1);
      shaftG.rotateX(-Math.PI / 2);
      shaftG.translate(0, 0, 0.5);
      this.aimFillMat = new Tn({
        color: 3729663,
        transparent: true,
        opacity: 0.58,
        blending: tu,
        side: Rn,
        depthWrite: false
      });
      this.aimShaft = new _e(shaftG, this.aimFillMat);
      this.aimShaft.position.y = 0.26;
      this.aimShaft.renderOrder = 5;
      this.aimArrowGroup.add(this.aimShaft);
      const headShape = new qt;
      headShape.setAttribute("position", new _t([
        0,
        0,
        1.35,
        -0.88,
        0,
        0,
        0.88,
        0,
        0
      ], 3));
      headShape.computeVertexNormals();
      this.aimArrowHead = new _e(headShape, this.aimFillMat);
      this.aimArrowHead.position.y = 0.27;
      this.aimArrowHead.renderOrder = 5;
      this.aimArrowGroup.add(this.aimArrowHead);
      this.aimGroup.add(this.aimArrowGroup);
      this.aimDashGroup = new ii;
      this.aimDashDots = [];
      const dotG = new Rs(0.42, 0.55);
      dotG.rotateX(-Math.PI / 2);
      for (let i = 0;i < 6; i++) {
        const d = new _e(dotG, this.aimFillMat);
        d.position.y = 0.26;
        d.renderOrder = 5;
        this.aimDashGroup.add(d);
        this.aimDashDots.push(d);
      }
      const destRingG = new bo(0.76, 1, 32);
      destRingG.rotateX(-Math.PI / 2);
      this.aimDestRing = new _e(destRingG, this.aimFillMat);
      this.aimDestRing.position.y = 0.27;
      this.aimDestRing.renderOrder = 5;
      this.aimDashGroup.add(this.aimDestRing);
      this.aimGroup.add(this.aimDashGroup);
      this.aimAoeGroup = new ii;
      const aoePlaneG = new Rs(2, 2);
      aoePlaneG.rotateX(-Math.PI / 2);
      this.aimAoeMat = new Tn({
        map: this.textures.baguaTex,
        color: 3729663,
        transparent: true,
        opacity: 0.36,
        blending: tu,
        side: Rn,
        depthWrite: false
      });
      this.aimAoeDisc = new _e(aoePlaneG, this.aimAoeMat);
      this.aimAoeDisc.position.y = 0.27;
      this.aimAoeDisc.renderOrder = 5;
      this.aimAoeGroup.add(this.aimAoeDisc);
      this.aimGroup.add(this.aimAoeGroup);
      const lockG = new bo(1.05, 1.24, 28);
      lockG.rotateX(-Math.PI / 2);
      const lockM = new Tn({
        color: 16731471,
        transparent: true,
        opacity: 0.75,
        side: Rn,
        depthWrite: false
      });
      this.targetLockRing = new _e(lockG, lockM);
      this.targetLockRing.visible = false;
      this.targetLockRing.renderOrder = 5;
      this.root.add(this.targetLockRing);
    }
    spawnSlash(x, y, z, yaw, radius = 1.8, color = 3729663, dur = 0.24, spin = 0, tilt = 0) {
      for (let i = 0;i < MAX_SLASHES; i++) {
        const s34 = this.slashes[i];
        if (!s34.active) {
          s34.active = true;
          s34.x = x;
          s34.y = y;
          s34.z = z;
          s34.yaw = yaw;
          s34.tilt = tilt;
          s34.spin = spin;
          s34.r0 = radius * 0.72;
          s34.r1 = radius * 1.18;
          s34.age = 0;
          s34.dur = dur;
          s34.color = color;
          return;
        }
      }
    }
    spawnBaguaCircle(x, z, radius = 3.8, color = 3729663, dur = 1.1, rotSpeed = 2.4) {
      for (let i = 0;i < MAX_CIRCLES; i++) {
        const c = this.circles[i];
        if (!c.active) {
          c.active = true;
          c.x = x;
          c.y = 0.25;
          c.z = z;
          c.radius = radius;
          c.rot = 0;
          c.rotSpeed = rotSpeed;
          c.age = 0;
          c.dur = dur;
          c.color = color;
          return;
        }
      }
    }
    spawnLightPillar(x, z, radius = 0.85, height = 13, color = 16110727, dur = 0.5, delay = 0) {
      for (let i = 0;i < MAX_PILLARS; i++) {
        const p = this.pillars[i];
        if (!p.active) {
          p.active = true;
          p.x = x;
          p.y = 0;
          p.z = z;
          p.radius = radius;
          p.height = height;
          p.delay = delay;
          p.age = 0;
          p.dur = dur;
          p.color = color;
          return;
        }
      }
    }
    spawnDashGhost(x, y, z, yaw, scale = 1.05, color = 3729663) {
      for (let i = 0;i < MAX_GHOSTS; i++) {
        const g = this.ghosts[i];
        if (!g.active) {
          g.active = true;
          g.x = x;
          g.y = y;
          g.z = z;
          g.yaw = yaw;
          g.scale = scale;
          g.age = 0;
          g.dur = 0.34;
          g.color = color;
          return;
        }
      }
    }
    spawnBurst(x, y, z, count = 8, color = 3729663, speed = 5.5, size = 1) {
      const capped = Math.min(count, 8);
      for (let n = 0;n < capped; n++) {
        const idx = this._particleCursor;
        this._particleCursor = (this._particleCursor + 1) % MAX_PARTICLES;
        const p = this.particles[idx];
        const ang = n / capped * Math.PI * 2 + idx % 7 * 0.31;
        const elev = 0.35 + idx * 13 % 10 * 0.08;
        const spd = speed * (0.55 + idx * 17 % 10 * 0.065);
        p.active = true;
        p.x = x;
        p.y = y;
        p.z = z;
        p.vx = Math.cos(ang) * spd;
        p.vy = elev * spd;
        p.vz = Math.sin(ang) * spd;
        p.gravity = 11.5;
        p.size = size;
        p.age = 0;
        p.dur = 0.36 + idx * 7 % 5 * 0.05;
        p.color = color;
      }
    }
    updateAimIndicator(player, aimState, timeSec) {
      if (!player || !player.alive || !aimState || !aimState.active) {
        this.aimGroup.visible = false;
        return;
      }
      this.aimGroup.visible = true;
      const colHex = aimState.canceling ? 16726832 : 3729663;
      this.aimRangeMat.color.setHex(colHex);
      this.aimFillMat.color.setHex(colHex);
      this.aimAoeMat.color.setHex(aimState.canceling ? 16726832 : 16110727);
      this.aimRangeRing.position.set(player.x, 0.25, player.z);
      this.aimRangeRing.scale.setScalar(aimState.maxRange);
      const yaw = Math.atan2(aimState.dirX, aimState.dirZ);
      this.aimArrowGroup.visible = aimState.mode === "arrow";
      this.aimDashGroup.visible = aimState.mode === "dash";
      this.aimAoeGroup.visible = aimState.mode === "aoe";
      if (aimState.mode === "arrow") {
        const shaftLen = Math.max(1.2, aimState.maxRange - 1.35);
        this.aimArrowGroup.position.set(player.x, 0, player.z);
        this.aimArrowGroup.rotation.y = yaw;
        this.aimShaft.scale.set(aimState.width || 1.15, 1, shaftLen);
        this.aimArrowHead.position.set(0, 0.27, shaftLen);
        this.aimArrowHead.scale.set((aimState.width || 1.15) * 0.95, 1, 1);
      } else if (aimState.mode === "dash") {
        const dist = Math.max(0.8, aimState.dist);
        const endX = player.x + aimState.dirX * dist;
        const endZ = player.z + aimState.dirZ * dist;
        for (let i = 0;i < this.aimDashDots.length; i++) {
          const t = (i + 0.6) / (this.aimDashDots.length + 0.8);
          const d = this.aimDashDots[i];
          d.position.set(player.x + aimState.dirX * dist * t, 0.26, player.z + aimState.dirZ * dist * t);
          d.rotation.y = yaw;
        }
        this.aimDestRing.position.set(endX, 0.27, endZ);
        this.aimDestRing.scale.setScalar(aimState.aoeRadius || 2.5);
      } else if (aimState.mode === "aoe") {
        const endX = player.x + aimState.dirX * aimState.dist;
        const endZ = player.z + aimState.dirZ * aimState.dist;
        this.aimAoeDisc.position.set(endX, 0.27, endZ);
        this.aimAoeDisc.scale.setScalar(aimState.aoeRadius || 4.3);
        this.aimAoeDisc.rotation.z = timeSec * 1.6;
      }
      this.aimGroup.updateMatrixWorld(true);
    }
    updateTargetLock(_target, _timeSec) {
      if (this.targetLockRing)
        this.targetLockRing.visible = false;
    }
    update(dt, projectiles) {
      let sCount = 0;
      for (let i = 0;i < MAX_SLASHES; i++) {
        const s34 = this.slashes[i];
        if (!s34.active)
          continue;
        s34.age += dt;
        if (s34.age >= s34.dur) {
          s34.active = false;
          continue;
        }
        const t = s34.age / s34.dur;
        const rad = s34.r0 + (s34.r1 - s34.r0) * (1 - (1 - t) * (1 - t));
        const fade = 1 - t;
        _pos2.set(s34.x, s34.y, s34.z);
        _euler2.set(s34.tilt, s34.yaw + s34.spin * s34.age, 0, "YXZ");
        _quat2.setFromEuler(_euler2);
        _scale2.set(rad, 1, rad * (0.85 + 0.3 * fade));
        _mat.compose(_pos2, _quat2, _scale2);
        _col.setHex(s34.color).multiplyScalar(0.5 + 0.7 * fade);
        packColorIntoMat(_mat, _col);
        this.slashMesh.setMatrixAt(sCount, _mat);
        sCount++;
      }
      syncInstancedPool(this.slashMesh, sCount);
      let cCount = 0;
      for (let i = 0;i < MAX_CIRCLES; i++) {
        const c = this.circles[i];
        if (!c.active)
          continue;
        c.age += dt;
        if (c.age >= c.dur) {
          c.active = false;
          continue;
        }
        c.rot += c.rotSpeed * dt;
        const t = c.age / c.dur;
        const grow = t < 0.14 ? t / 0.14 : 1;
        const fade = t > 0.75 ? (1 - t) / 0.25 : 1;
        _pos2.set(c.x, c.y, c.z);
        _euler2.set(0, c.rot, 0);
        _quat2.setFromEuler(_euler2);
        _scale2.set(c.radius * grow, 1, c.radius * grow);
        _mat.compose(_pos2, _quat2, _scale2);
        _col.setHex(c.color).multiplyScalar(fade * 0.78);
        packColorIntoMat(_mat, _col);
        this.circleMesh.setMatrixAt(cCount, _mat);
        cCount++;
      }
      syncInstancedPool(this.circleMesh, cCount);
      let pCount = 0;
      for (let i = 0;i < MAX_PILLARS; i++) {
        const p = this.pillars[i];
        if (!p.active)
          continue;
        if (p.delay > 0) {
          p.delay -= dt;
          continue;
        }
        p.age += dt;
        if (p.age >= p.dur) {
          p.active = false;
          continue;
        }
        const t = p.age / p.dur;
        const w2 = p.radius * (t < 0.2 ? t / 0.2 : Math.max(0.08, 1 - (t - 0.2) / 0.8));
        _pos2.set(p.x, p.y, p.z);
        _quat2.identity();
        _scale2.set(w2, p.height * (0.65 + 0.35 * (1 - t)), w2);
        _mat.compose(_pos2, _quat2, _scale2);
        _col.setHex(p.color).multiplyScalar(0.68 * (1 - t * 0.65));
        packColorIntoMat(_mat, _col);
        this.pillarMesh.setMatrixAt(pCount, _mat);
        pCount++;
      }
      syncInstancedPool(this.pillarMesh, pCount);
      let gCount = 0;
      for (let i = 0;i < MAX_GHOSTS; i++) {
        const g = this.ghosts[i];
        if (!g.active)
          continue;
        g.age += dt;
        if (g.age >= g.dur) {
          g.active = false;
          continue;
        }
        const fade = 1 - g.age / g.dur;
        _pos2.set(g.x, g.y, g.z);
        _euler2.set(0, g.yaw, 0);
        _quat2.setFromEuler(_euler2);
        _scale2.setScalar(g.scale * (0.94 + 0.08 * fade));
        _mat.compose(_pos2, _quat2, _scale2);
        _col.setHex(g.color).multiplyScalar(fade * 0.85);
        packColorIntoMat(_mat, _col);
        this.ghostMesh.setMatrixAt(gCount, _mat);
        gCount++;
      }
      syncInstancedPool(this.ghostMesh, gCount);
      let spCount = 0;
      for (let i = 0;i < MAX_PARTICLES; i++) {
        const pt = this.particles[i];
        if (!pt.active)
          continue;
        pt.age += dt;
        if (pt.age >= pt.dur) {
          pt.active = false;
          continue;
        }
        pt.vy -= pt.gravity * dt;
        pt.x += pt.vx * dt;
        pt.y = Math.max(0.05, pt.y + pt.vy * dt);
        pt.z += pt.vz * dt;
        const fade = 1 - pt.age / pt.dur;
        _pos2.set(pt.x, pt.y, pt.z);
        _euler2.set(pt.age * 8, pt.age * 6, 0);
        _quat2.setFromEuler(_euler2);
        _scale2.setScalar(pt.size * fade);
        _mat.compose(_pos2, _quat2, _scale2);
        _col.setHex(pt.color).multiplyScalar(0.65 + 0.55 * fade);
        packColorIntoMat(_mat, _col);
        this.particleMesh.setMatrixAt(spCount, _mat);
        spCount++;
      }
      syncInstancedPool(this.particleMesh, spCount);
      let prCount = 0;
      if (projectiles) {
        for (let i = 0;i < projectiles.length && prCount < MAX_PROJ_VIS; i++) {
          const pr2 = projectiles[i];
          if (!pr2.active)
            continue;
          _pos2.set(pr2.x, pr2.y, pr2.z);
          const yaw = Math.atan2(pr2.vx, pr2.vz);
          _euler2.set(0, yaw, pr2.roll || 0, "YXZ");
          _quat2.setFromEuler(_euler2);
          if (pr2.kind === "wave") {
            _scale2.set(2.4, 0.45, 1.35);
          } else if (pr2.kind === "tower") {
            _scale2.set(1.55, 1.55, 1.55);
          } else if (pr2.kind === "orb") {
            _scale2.set(1.35, 1.35, 1.35);
          } else {
            _scale2.set(0.65, 0.65, 1.45);
          }
          _mat.compose(_pos2, _quat2, _scale2);
          _col.setHex(pr2.color);
          packColorIntoMat(_mat, _col);
          this.projMesh.setMatrixAt(prCount, _mat);
          prCount++;
        }
      }
      syncInstancedPool(this.projMesh, prCount);
    }
  }

  // apps/moba-3d/src/engine/character.js
  var B = {
    ROOT: 0,
    PELVIS: 1,
    TORSO: 2,
    HEAD: 3,
    CAPE_TOP: 4,
    CAPE_BOT: 5,
    SHOULDER_L: 6,
    FOREARM_L: 7,
    HAND_L: 8,
    SHOULDER_R: 9,
    FOREARM_R: 10,
    HAND_R: 11,
    THIGH_L: 12,
    CALF_L: 13,
    THIGH_R: 14,
    CALF_R: 15
  };
  var BONE_SPEC = [
    { name: "Root", parent: -1, pos: [0, 0, 0] },
    { name: "Pelvis", parent: 0, pos: [0, 0.96, 0] },
    { name: "Torso", parent: 1, pos: [0, 0.24, 0] },
    { name: "Head", parent: 2, pos: [0, 0.56, 0] },
    { name: "CapeTop", parent: 2, pos: [0, 0.46, -0.2] },
    { name: "CapeBot", parent: 4, pos: [0, -0.46, -0.05] },
    { name: "ShoulderL", parent: 2, pos: [-0.36, 0.44, 0] },
    { name: "ForearmL", parent: 6, pos: [-0.1, -0.34, 0] },
    { name: "HandL", parent: 7, pos: [0, -0.3, 0.04] },
    { name: "ShoulderR", parent: 2, pos: [0.36, 0.44, 0] },
    { name: "ForearmR", parent: 9, pos: [0.1, -0.34, 0] },
    { name: "HandR", parent: 10, pos: [0, -0.3, 0.04] },
    { name: "ThighL", parent: 1, pos: [-0.19, -0.06, 0] },
    { name: "CalfL", parent: 12, pos: [0, -0.44, 0] },
    { name: "ThighR", parent: 1, pos: [0.19, -0.06, 0] },
    { name: "CalfR", parent: 14, pos: [0, -0.44, 0] }
  ];
  var BIND_WORLD = (() => {
    const out = [];
    for (let i = 0;i < BONE_SPEC.length; i++) {
      const s34 = BONE_SPEC[i];
      if (s34.parent < 0) {
        out.push([s34.pos[0], s34.pos[1], s34.pos[2]]);
      } else {
        const p = out[s34.parent];
        out.push([p[0] + s34.pos[0], p[1] + s34.pos[1], p[2] + s34.pos[2]]);
      }
    }
    return out;
  })();
  var HERO_CLASSES = {
    warrior: {
      id: "warrior",
      title: "苍龙剑圣",
      role: "战士",
      scale: 1.06,
      moveSpeed: 6.4,
      attackRange: 2.85,
      maxHp: 3450,
      atk: 195,
      armor: 95,
      critRate: 0.24,
      attackCue: "attack_sword"
    },
    assassin: {
      id: "assassin",
      title: "影刃鬼武",
      role: "刺客",
      scale: 1,
      moveSpeed: 7.25,
      attackRange: 2.55,
      maxHp: 2750,
      atk: 245,
      armor: 62,
      critRate: 0.38,
      attackCue: "attack_blade"
    },
    mage: {
      id: "mage",
      title: "玄冰天女",
      role: "法师",
      scale: 1,
      moveSpeed: 6,
      attackRange: 8.6,
      maxHp: 2650,
      atk: 220,
      armor: 56,
      critRate: 0.2,
      attackCue: "attack_magic"
    },
    marksman: {
      id: "marksman",
      title: "流火神射",
      role: "射手",
      scale: 1,
      moveSpeed: 6.15,
      attackRange: 9.4,
      maxHp: 2580,
      atk: 228,
      armor: 54,
      critRate: 0.34,
      attackCue: "attack_bow"
    },
    tank: {
      id: "tank",
      title: "玄武重卫",
      role: "坦克",
      scale: 1.18,
      moveSpeed: 5.85,
      attackRange: 2.75,
      maxHp: 4650,
      atk: 158,
      armor: 155,
      critRate: 0.12,
      attackCue: "attack_tank"
    }
  };
  var CLASS_ORDER = ["warrior", "assassin", "mage", "marksman", "tank"];
  var _skinnedGeomCache = new Map;
  var _sharedClips = null;
  function buildHeroSkinnedGeometry(classId, team) {
    const key = classId + "_" + team;
    if (_skinnedGeomCache.has(key))
      return _skinnedGeomCache.get(key);
    const isBlue = team === 0;
    const teamMain = isBlue ? 1932794 : 14753096;
    const teamBright = isBlue ? 3729663 : 16739146;
    const teamCape = isBlue ? 1003448 : 10424889;
    const goldTrim = 15911275;
    const steelDark = classId === "assassin" ? 2369848 : classId === "tank" ? 3753300 : 3359061;
    const armorPlate = classId === "warrior" ? isBlue ? 14412542 : 16574451 : classId === "mage" ? isBlue ? 12248829 : 16698835 : classId === "marksman" ? 14870768 : classId === "tank" ? 6583435 : 4144966;
    const skinTone = 15978422;
    const parts = [];
    const addPart = (geom, x, y, z, col, boneA, wA = 1, boneB = 0, wB = 0) => {
      geom.translate(x, y, z);
      parts.push(tagSkinnedPart(geom, col, boneA, wA, boneB, wB));
    };
    const [px2, py2, pz] = BIND_WORLD[B.PELVIS];
    addPart(new vr(0.24, 0.21, 0.24, 8), px2, py2, pz, steelDark, B.PELVIS);
    addPart(new vr(0.26, 0.26, 0.08, 8), px2, py2 + 0.09, pz, goldTrim, B.PELVIS);
    const frontFlap = new Ni(0.26, 0.34, 0.07);
    addPart(frontFlap, px2, py2 - 0.14, pz + 0.19, teamMain, B.PELVIS);
    const backFlap = new Ni(0.3, 0.36, 0.07);
    addPart(backFlap, px2, py2 - 0.15, pz - 0.19, teamMain, B.PELVIS);
    const [tx2, ty2, tz] = BIND_WORLD[B.TORSO];
    const chestW = classId === "tank" ? 0.38 : 0.3;
    addPart(new vr(chestW, 0.23, 0.52, 8), tx2, ty2 + 0.24, tz, armorPlate, B.TORSO);
    const core = new Rr(0.12, 0);
    core.scale(1, 1.25, 0.65);
    addPart(core, tx2, ty2 + 0.3, tz + chestW * 0.88, teamBright, B.TORSO);
    const collar = new vr(0.26, 0.31, 0.11, 8);
    addPart(collar, tx2, ty2 + 0.48, tz, goldTrim, B.TORSO);
    const [hx2, hy2, hz] = BIND_WORLD[B.HEAD];
    addPart(new Ni(0.3, 0.32, 0.3), hx2, hy2 + 0.16, hz, skinTone, B.HEAD);
    const helmDome = new yr(0.24, 0.3, 6);
    addPart(helmDome, hx2, hy2 + 0.34, hz - 0.02, teamMain, B.HEAD);
    addPart(new Ni(0.34, 0.08, 0.32), hx2, hy2 + 0.25, hz + 0.02, goldTrim, B.HEAD);
    if (classId === "warrior") {
      const plume = new yr(0.09, 0.52, 5);
      plume.rotateX(-0.55);
      addPart(plume, hx2, hy2 + 0.52, hz - 0.15, teamBright, B.HEAD);
      for (const s34 of [-1, 1]) {
        const wing = new Ni(0.06, 0.26, 0.16);
        wing.rotateZ(-s34 * 0.42);
        addPart(wing, hx2 + s34 * 0.21, hy2 + 0.34, hz, goldTrim, B.HEAD);
      }
    } else if (classId === "assassin") {
      addPart(new Ni(0.31, 0.15, 0.31), hx2, hy2 + 0.1, hz + 0.02, steelDark, B.HEAD);
      for (const s34 of [-1, 1]) {
        const tail = new Ni(0.1, 0.06, 0.42);
        tail.rotateX(-0.25);
        addPart(tail, hx2 + s34 * 0.08, hy2 + 0.18, hz - 0.3, teamBright, B.HEAD);
      }
    } else if (classId === "mage") {
      const crown = new yr(0.16, 0.38, 6);
      addPart(crown, hx2, hy2 + 0.46, hz, goldTrim, B.HEAD);
      const halo = new Ao(0.46, 0.045, 5, 18);
      addPart(halo, tx2, ty2 + 0.48, tz - 0.24, teamBright, B.TORSO);
    } else if (classId === "marksman") {
      for (const s34 of [-1, 1]) {
        const feather = new yr(0.06, 0.44, 4);
        feather.rotateX(-0.48);
        feather.rotateZ(-s34 * 0.32);
        addPart(feather, hx2 + s34 * 0.18, hy2 + 0.4, hz - 0.1, goldTrim, B.HEAD);
      }
    } else if (classId === "tank") {
      for (const s34 of [-1, 1]) {
        const horn = new yr(0.09, 0.42, 5);
        horn.rotateZ(-s34 * 0.78);
        addPart(horn, hx2 + s34 * 0.28, hy2 + 0.36, hz + 0.04, goldTrim, B.HEAD);
      }
    }
    const [c1x, c1y, c1z] = BIND_WORLD[B.CAPE_TOP];
    const [c2x, c2y, c2z] = BIND_WORLD[B.CAPE_BOT];
    const capeW = classId === "tank" ? 0.72 : classId === "assassin" ? 0.42 : 0.58;
    const capeUpper = new Ni(capeW, 0.48, 0.05);
    capeUpper.rotateX(0.12);
    addPart(capeUpper, c1x, c1y - 0.22, c1z - 0.03, teamCape, B.CAPE_TOP, 0.75, B.TORSO, 0.25);
    const capeLower = new Ni(capeW * 1.12, 0.56, 0.05);
    capeLower.rotateX(0.18);
    addPart(capeLower, c2x, c2y - 0.24, c2z - 0.06, teamMain, B.CAPE_BOT, 0.85, B.CAPE_TOP, 0.15);
    const capeTrim = new Ni(capeW * 1.14, 0.08, 0.06);
    addPart(capeTrim, c2x, c2y - 0.5, c2z - 0.1, goldTrim, B.CAPE_BOT);
    for (const isLeft of [true, false]) {
      const sIdx = isLeft ? B.SHOULDER_L : B.SHOULDER_R;
      const fIdx = isLeft ? B.FOREARM_L : B.FOREARM_R;
      const hIdx = isLeft ? B.HAND_L : B.HAND_R;
      const sSign = isLeft ? -1 : 1;
      const [sx2, sy2, sz] = BIND_WORLD[sIdx];
      const [fx2, fy2, fz] = BIND_WORLD[fIdx];
      const [wx2, wy2, wz] = BIND_WORLD[hIdx];
      const pSize = classId === "tank" ? 0.26 : 0.19;
      const pauldron = new uo(pSize, 0);
      pauldron.scale(1.15, 0.85, 1.05);
      addPart(pauldron, sx2 + sSign * 0.05, sy2 + 0.03, sz, teamMain, sIdx);
      const pRim = new Ni(pSize * 1.7, 0.07, pSize * 1.5);
      pRim.rotateZ(sSign * -0.25);
      addPart(pRim, sx2 + sSign * 0.06, sy2 - 0.05, sz, goldTrim, sIdx);
      addPart(new vr(0.1, 0.09, 0.32, 6), (sx2 + fx2) * 0.5, (sy2 + fy2) * 0.5, sz, steelDark, sIdx);
      addPart(new vr(0.11, 0.095, 0.3, 6), fx2, (fy2 + wy2) * 0.5, (fz + wz) * 0.5, armorPlate, fIdx);
      addPart(new Ni(0.14, 0.14, 0.15), wx2, wy2, wz, goldTrim, hIdx);
    }
    for (const isLeft of [true, false]) {
      const tIdx = isLeft ? B.THIGH_L : B.THIGH_R;
      const cIdx = isLeft ? B.CALF_L : B.CALF_R;
      const [lx2, ly2, lz] = BIND_WORLD[tIdx];
      const [cx2, cy2, cz] = BIND_WORLD[cIdx];
      addPart(new vr(0.13, 0.11, 0.42, 6), lx2, (ly2 + cy2) * 0.5, lz, steelDark, tIdx);
      addPart(new Rr(0.11, 0), cx2, cy2 + 0.03, cz + 0.08, goldTrim, cIdx);
      addPart(new vr(0.115, 0.095, 0.4, 6), cx2, cy2 - 0.2, cz, armorPlate, cIdx);
      addPart(new Ni(0.17, 0.12, 0.28), cx2, 0.06, cz + 0.05, teamMain, cIdx);
    }
    const [hlx, hly, hlz] = BIND_WORLD[B.HAND_L];
    const [hrx, hry, hrz] = BIND_WORLD[B.HAND_R];
    if (classId === "warrior") {
      const hilt = new vr(0.045, 0.05, 0.42, 6);
      hilt.rotateX(Math.PI / 2);
      addPart(hilt, hrx, hry, hrz + 0.1, steelDark, B.HAND_R);
      const guard = new Ni(0.48, 0.11, 0.14);
      addPart(guard, hrx, hry, hrz + 0.3, goldTrim, B.HAND_R);
      const gem = new Rr(0.1, 0);
      addPart(gem, hrx, hry, hrz + 0.32, teamBright, B.HAND_R);
      const bladeBody = new Ni(0.19, 0.06, 1.38);
      addPart(bladeBody, hrx, hry, hrz + 1.04, 14873087, B.HAND_R);
      const bladeFuller = new Ni(0.08, 0.075, 1.18);
      addPart(bladeFuller, hrx, hry, hrz + 0.98, teamBright, B.HAND_R);
      const bladeTip = new yr(0.135, 0.38, 4);
      bladeTip.rotateY(Math.PI / 4);
      bladeTip.rotateX(Math.PI / 2);
      addPart(bladeTip, hrx, hry, hrz + 1.9, teamBright, B.HAND_R);
    } else if (classId === "assassin") {
      for (const [wx2, wy2, wz, bIdx] of [
        [hlx, hly, hlz, B.HAND_L],
        [hrx, hry, hrz, B.HAND_R]
      ]) {
        const grip = new vr(0.038, 0.038, 0.28, 6);
        grip.rotateX(Math.PI / 2);
        addPart(grip, wx2, wy2, wz + 0.06, goldTrim, bIdx);
        const bladeFwd = new yr(0.09, 0.92, 4);
        bladeFwd.scale(0.55, 1, 1.2);
        bladeFwd.rotateX(Math.PI / 2);
        addPart(bladeFwd, wx2, wy2, wz + 0.62, teamBright, bIdx);
        const bladeBack = new yr(0.065, 0.45, 4);
        bladeBack.rotateX(-Math.PI / 2);
        addPart(bladeBack, wx2, wy2, wz - 0.22, 14870768, bIdx);
      }
    } else if (classId === "mage") {
      const shaft = new vr(0.042, 0.036, 1.95, 6);
      shaft.rotateX(0.32);
      addPart(shaft, hrx, hry + 0.42, hrz + 0.25, goldTrim, B.HAND_R);
      const headRing = new Ao(0.24, 0.04, 6, 16);
      addPart(headRing, hrx, hry + 1.32, hrz + 0.56, goldTrim, B.HAND_R);
      const staffGem = new Rr(0.17, 0);
      addPart(staffGem, hrx, hry + 1.32, hrz + 0.56, teamBright, B.HAND_R);
      const leftOrb = new Rr(0.14, 1);
      addPart(leftOrb, hlx, hly + 0.14, hlz + 0.18, teamBright, B.HAND_L);
    } else if (classId === "marksman") {
      const bowArc = new Ao(0.68, 0.048, 6, 16, Math.PI * 1.18);
      bowArc.rotateZ(-Math.PI * 0.59);
      bowArc.rotateY(Math.PI / 2);
      addPart(bowArc, hlx, hly + 0.1, hlz + 0.18, goldTrim, B.HAND_L);
      for (const s34 of [-1, 1]) {
        const tip = new yr(0.07, 0.28, 4);
        tip.rotateX(s34 * 0.4);
        addPart(tip, hlx, hly + 0.1 + s34 * 0.68, hlz + 0.28, teamBright, B.HAND_L);
      }
      const arrow = new vr(0.025, 0.025, 0.95, 5);
      arrow.rotateX(Math.PI / 2);
      addPart(arrow, hrx, hry + 0.04, hrz + 0.48, teamBright, B.HAND_R);
    } else if (classId === "tank") {
      const shieldMain = new Ni(0.14, 1.26, 0.86);
      shieldMain.rotateY(0.35);
      addPart(shieldMain, hlx - 0.12, hly + 0.18, hlz + 0.26, teamMain, B.HAND_L);
      const shieldRim = new Ni(0.17, 1.34, 0.12);
      shieldRim.rotateY(0.35);
      addPart(shieldRim, hlx - 0.12, hly + 0.18, hlz + 0.66, goldTrim, B.HAND_L);
      const shieldBoss = new Rr(0.19, 0);
      addPart(shieldBoss, hlx - 0.18, hly + 0.2, hlz + 0.34, teamBright, B.HAND_L);
      const maceShaft = new vr(0.05, 0.045, 0.95, 6);
      maceShaft.rotateX(Math.PI / 2);
      addPart(maceShaft, hrx, hry, hrz + 0.35, steelDark, B.HAND_R);
      const maceHead = new uo(0.24, 0);
      addPart(maceHead, hrx, hry, hrz + 0.88, goldTrim, B.HAND_R);
    }
    const merged = mergeGeometries(parts);
    merged.boundingSphere = new be(new w(0, 1.25, 0), 3.6);
    _skinnedGeomCache.set(key, merged);
    return merged;
  }
  function buildUnifiedRosterGeometry(heroes) {
    let totalVerts = 0;
    const geoms = [];
    for (let i = 0;i < heroes.length; i++) {
      const h = heroes[i];
      const g = buildHeroSkinnedGeometry(h.classId, h.team);
      geoms.push(g);
      totalVerts += g.attributes.position.count;
    }
    const posOut = new Float32Array(totalVerts * 3);
    const normOut = new Float32Array(totalVerts * 3);
    const colOut = new Float32Array(totalVerts * 3);
    const skinIdxOut = new Float32Array(totalVerts * 4);
    const skinWgtOut = new Float32Array(totalVerts * 4);
    const slotOut = new Float32Array(totalVerts);
    let vOffset = 0;
    for (let i = 0;i < geoms.length; i++) {
      const g = geoms[i];
      const cnt = g.attributes.position.count;
      posOut.set(g.attributes.position.array, vOffset * 3);
      normOut.set(g.attributes.normal.array, vOffset * 3);
      colOut.set(g.attributes.color.array, vOffset * 3);
      skinIdxOut.set(g.attributes.skinIndex.array, vOffset * 4);
      skinWgtOut.set(g.attributes.skinWeight.array, vOffset * 4);
      slotOut.fill(i, vOffset, vOffset + cnt);
      vOffset += cnt;
    }
    const out = new qt;
    out.setAttribute("position", new ie(posOut, 3));
    out.setAttribute("normal", new ie(normOut, 3));
    out.setAttribute("color", new ie(colOut, 3));
    out.setAttribute("skinIndex", new _t(skinIdxOut, 4));
    out.setAttribute("skinWeight", new _t(skinWgtOut, 4));
    out.setAttribute("aHeroSlot", new _t(slotOut, 1));
    out.boundingSphere = new be(new w(0, 1.25, 0), 120);
    return out;
  }
  function qFromEuler(rx2, ry2, rz) {
    const q = new Ue().setFromEuler(new je(rx2, ry2, rz, "XYZ"));
    return [q.x, q.y, q.z, q.w];
  }
  function rotTrack(boneName, times, eulerTriples) {
    const values = new Float32Array(times.length * 4);
    for (let i = 0;i < times.length; i++) {
      const [rx2, ry2, rz] = eulerTriples[i];
      const q = qFromEuler(rx2, ry2, rz);
      values[i * 4] = q[0];
      values[i * 4 + 1] = q[1];
      values[i * 4 + 2] = q[2];
      values[i * 4 + 3] = q[3];
    }
    return new Vi(boneName + ".quaternion", times, values);
  }
  function posTrack(boneName, times, vecTriples) {
    const values = new Float32Array(times.length * 3);
    for (let i = 0;i < times.length; i++) {
      values[i * 3] = vecTriples[i][0];
      values[i * 3 + 1] = vecTriples[i][1];
      values[i * 3 + 2] = vecTriples[i][2];
    }
    return new Hi(boneName + ".position", times, values);
  }
  function getHeroAnimationClips() {
    if (_sharedClips)
      return _sharedClips;
    const tIdle = [0, 0.8, 1.6];
    const clipIdle = new Gi("Idle", 1.6, [
      posTrack("Pelvis", tIdle, [[0, 0.96, 0], [0, 0.99, 0], [0, 0.96, 0]]),
      rotTrack("Torso", tIdle, [[0.04, -0.14, 0], [0.01, -0.1, 0], [0.04, -0.14, 0]]),
      rotTrack("ShoulderL", tIdle, [[-0.22, 0, 0.16], [-0.28, 0, 0.2], [-0.22, 0, 0.16]]),
      rotTrack("ForearmL", tIdle, [[-0.45, 0, 0], [-0.52, 0, 0], [-0.45, 0, 0]]),
      rotTrack("ShoulderR", tIdle, [[-0.32, 0.15, -0.18], [-0.25, 0.12, -0.22], [-0.32, 0.15, -0.18]]),
      rotTrack("ForearmR", tIdle, [[-0.38, 0, 0], [-0.3, 0, 0], [-0.38, 0, 0]]),
      rotTrack("CapeTop", tIdle, [[0.14, 0, 0], [0.24, 0.04, 0], [0.14, 0, 0]]),
      rotTrack("CapeBot", tIdle, [[0.1, 0, 0], [0.22, -0.05, 0], [0.1, 0, 0]]),
      rotTrack("ThighL", tIdle, [[-0.08, 0, -0.05], [-0.05, 0, -0.05], [-0.08, 0, -0.05]]),
      rotTrack("CalfL", tIdle, [[0.14, 0, 0], [0.09, 0, 0], [0.14, 0, 0]]),
      rotTrack("ThighR", tIdle, [[0.08, 0, 0.05], [0.05, 0, 0.05], [0.08, 0, 0.05]]),
      rotTrack("CalfR", tIdle, [[0.1, 0, 0], [0.06, 0, 0], [0.1, 0, 0]])
    ]);
    const tRun = [0, 0.14, 0.28, 0.42, 0.56];
    const clipRun = new Gi("Run", 0.56, [
      posTrack("Pelvis", tRun, [[0, 0.93, 0], [0, 1.01, 0], [0, 0.93, 0], [0, 1.01, 0], [0, 0.93, 0]]),
      rotTrack("Torso", tRun, [[0.24, 0.16, 0], [0.22, 0, 0], [0.24, -0.16, 0], [0.22, 0, 0], [0.24, 0.16, 0]]),
      rotTrack("Head", tRun, [[-0.16, -0.1, 0], [-0.14, 0, 0], [-0.16, 0.1, 0], [-0.14, 0, 0], [-0.16, -0.1, 0]]),
      rotTrack("ShoulderL", tRun, [[0.62, 0, 0.15], [0, 0, 0.15], [-0.72, 0, 0.15], [0, 0, 0.15], [0.62, 0, 0.15]]),
      rotTrack("ForearmL", tRun, [[-0.55, 0, 0], [-0.7, 0, 0], [-0.85, 0, 0], [-0.7, 0, 0], [-0.55, 0, 0]]),
      rotTrack("ShoulderR", tRun, [[-0.65, 0, -0.18], [-0.1, 0, -0.18], [0.52, 0, -0.18], [-0.1, 0, -0.18], [-0.65, 0, -0.18]]),
      rotTrack("ForearmR", tRun, [[-0.72, 0, 0], [-0.55, 0, 0], [-0.45, 0, 0], [-0.55, 0, 0], [-0.72, 0, 0]]),
      rotTrack("ThighL", tRun, [[-0.78, 0, 0], [0.05, 0, 0], [0.68, 0, 0], [-0.1, 0, 0], [-0.78, 0, 0]]),
      rotTrack("CalfL", tRun, [[0.22, 0, 0], [0.85, 0, 0], [0.18, 0, 0], [0.12, 0, 0], [0.22, 0, 0]]),
      rotTrack("ThighR", tRun, [[0.68, 0, 0], [-0.1, 0, 0], [-0.78, 0, 0], [0.05, 0, 0], [0.68, 0, 0]]),
      rotTrack("CalfR", tRun, [[0.18, 0, 0], [0.12, 0, 0], [0.22, 0, 0], [0.85, 0, 0], [0.18, 0, 0]]),
      rotTrack("CapeTop", tRun, [[0.58, 0.05, 0], [0.68, 0, 0], [0.58, -0.05, 0], [0.68, 0, 0], [0.58, 0.05, 0]]),
      rotTrack("CapeBot", tRun, [[0.34, -0.08, 0], [0.46, 0, 0], [0.34, 0.08, 0], [0.46, 0, 0], [0.34, -0.08, 0]])
    ]);
    const tAtk1 = [0, 0.11, 0.23, 0.42];
    const clipAttack1 = new Gi("Attack1", 0.42, [
      rotTrack("Torso", tAtk1, [[0.05, -0.45, 0], [-0.08, -0.68, 0], [0.24, 0.65, 0], [0.04, -0.14, 0]]),
      rotTrack("ShoulderR", tAtk1, [[-0.4, 0, -0.2], [-1.75, -0.35, -0.45], [0.35, 0.55, -0.25], [-0.32, 0.15, -0.18]]),
      rotTrack("ForearmR", tAtk1, [[-0.4, 0, 0], [-0.75, 0, 0], [-0.1, 0, 0], [-0.38, 0, 0]]),
      rotTrack("HandR", tAtk1, [[0, 0, 0], [-0.3, 0, 0], [0.55, 0, -0.25], [0, 0, 0]]),
      rotTrack("ShoulderL", tAtk1, [[-0.3, 0, 0.2], [-0.55, 0.2, 0.3], [0.35, -0.3, 0.4], [-0.22, 0, 0.16]]),
      rotTrack("CapeTop", tAtk1, [[0.18, 0, 0], [0.32, 0.28, 0], [0.52, -0.35, 0], [0.16, 0, 0]])
    ]);
    const tAtk2 = [0, 0.11, 0.24, 0.42];
    const clipAttack2 = new Gi("Attack2", 0.42, [
      rotTrack("Torso", tAtk2, [[0.12, 0.48, 0], [0.05, 0.72, 0], [0.22, -0.72, 0], [0.04, -0.14, 0]]),
      rotTrack("ShoulderR", tAtk2, [[0.1, 0.4, -0.2], [0.25, 0.85, -0.65], [-1.05, -0.65, -0.3], [-0.32, 0.15, -0.18]]),
      rotTrack("ShoulderL", tAtk2, [[-0.4, 0, 0.2], [-1.35, 0.3, 0.45], [0.28, -0.45, 0.25], [-0.22, 0, 0.16]]),
      rotTrack("HandR", tAtk2, [[0, 0, 0], [0.25, 0.4, 0], [0.45, -0.35, 0.2], [0, 0, 0]]),
      rotTrack("CapeTop", tAtk2, [[0.2, 0, 0], [0.38, -0.3, 0], [0.55, 0.35, 0], [0.16, 0, 0]])
    ]);
    const tSk1 = [0, 0.14, 0.28, 0.48];
    const clipSkill1 = new Gi("Skill1", 0.48, [
      posTrack("Pelvis", tSk1, [[0, 0.96, 0], [0, 0.86, -0.08], [0, 0.94, 0.14], [0, 0.96, 0]]),
      rotTrack("Torso", tSk1, [[0.04, -0.14, 0], [-0.22, -0.52, 0], [0.34, 0.42, 0], [0.04, -0.14, 0]]),
      rotTrack("ShoulderR", tSk1, [[-0.32, 0, -0.2], [-2.25, -0.2, -0.15], [0.22, 0.28, -0.15], [-0.32, 0.15, -0.18]]),
      rotTrack("ShoulderL", tSk1, [[-0.22, 0, 0.2], [-1.95, 0.35, 0.15], [0.15, -0.2, 0.35], [-0.22, 0, 0.16]]),
      rotTrack("HandR", tSk1, [[0, 0, 0], [-0.45, 0, 0], [0.68, 0, 0], [0, 0, 0]]),
      rotTrack("CapeTop", tSk1, [[0.15, 0, 0], [0.1, 0.15, 0], [0.72, -0.15, 0], [0.15, 0, 0]])
    ]);
    const tSk2 = [0, 0.15, 0.32, 0.46];
    const clipSkill2 = new Gi("Skill2", 0.46, [
      posTrack("Pelvis", tSk2, [[0, 0.96, 0], [0, 0.82, 0.18], [0, 0.92, 0.05], [0, 0.96, 0]]),
      rotTrack("Torso", tSk2, [[0.42, 0, 0], [0.55, 1.9, 0], [0.32, 4.1, 0], [0.04, 6.14, 0]]),
      rotTrack("ShoulderR", tSk2, [[0.2, 0, -1.1], [0, 0, -1.35], [0, 0, -1.25], [-0.32, 0.15, -0.18]]),
      rotTrack("ShoulderL", tSk2, [[0.2, 0, 1.1], [0, 0, 1.35], [0, 0, 1.25], [-0.22, 0, 0.16]]),
      rotTrack("CapeTop", tSk2, [[0.78, 0, 0], [0.92, -0.4, 0], [0.85, 0.4, 0], [0.18, 0, 0]])
    ]);
    const tUlt = [0, 0.12, 0.34, 0.5, 0.72];
    const clipUlt = new Gi("Ult", 0.72, [
      posTrack("Root", tUlt, [[0, 0, 0], [0, -0.12, 0], [0, 2.35, 0], [0, 0, 0], [0, 0, 0]]),
      posTrack("Pelvis", tUlt, [[0, 0.96, 0], [0, 0.76, 0], [0, 1.04, 0], [0, 0.72, 0.12], [0, 0.96, 0]]),
      rotTrack("Torso", tUlt, [[0.1, 0, 0], [0.35, 0, 0], [-0.28, 0, 0], [0.52, 0, 0], [0.04, -0.14, 0]]),
      rotTrack("ShoulderR", tUlt, [[-0.3, 0, -0.2], [0.35, 0, -0.4], [-2.55, -0.2, -0.1], [0.38, 0.15, -0.2], [-0.32, 0.15, -0.18]]),
      rotTrack("ShoulderL", tUlt, [[-0.2, 0, 0.2], [0.35, 0, 0.4], [-2.45, 0.2, 0.1], [0.32, -0.15, 0.2], [-0.22, 0, 0.16]]),
      rotTrack("HandR", tUlt, [[0, 0, 0], [0, 0, 0], [-0.45, 0, 0], [0.75, 0, 0], [0, 0, 0]]),
      rotTrack("ThighL", tUlt, [[-0.1, 0, 0], [-0.65, 0, 0], [-0.55, 0, -0.15], [-0.72, 0, -0.15], [-0.08, 0, -0.05]]),
      rotTrack("ThighR", tUlt, [[0.1, 0, 0], [-0.55, 0, 0], [0.35, 0, 0.15], [-0.45, 0, 0.15], [0.08, 0, 0.05]]),
      rotTrack("CapeTop", tUlt, [[0.2, 0, 0], [0.3, 0, 0], [0.95, 0, 0], [0.15, 0, 0], [0.16, 0, 0]])
    ]);
    const tDie = [0, 0.22, 0.5, 0.65];
    const clipDeath = new Gi("Death", 0.65, [
      posTrack("Pelvis", tDie, [[0, 0.96, 0], [0, 0.82, -0.15], [0, 0.24, -0.45], [0, 0.18, -0.52]]),
      rotTrack("Pelvis", tDie, [[0, 0, 0], [-0.42, 0.15, 0], [-1.38, 0.22, 0], [-1.52, 0.22, 0]]),
      rotTrack("ShoulderR", tDie, [[-0.3, 0, -0.2], [-0.9, 0, -0.8], [0.1, 0, -1.35], [0.1, 0, -1.42]]),
      rotTrack("ShoulderL", tDie, [[-0.2, 0, 0.2], [-0.8, 0, 0.8], [0.1, 0, 1.35], [0.1, 0, 1.42]]),
      rotTrack("Head", tDie, [[0, 0, 0], [-0.35, 0, 0], [0.2, 0.3, 0], [0.25, 0.35, 0]])
    ]);
    _sharedClips = {
      Idle: clipIdle,
      Run: clipRun,
      Attack1: clipAttack1,
      Attack2: clipAttack2,
      Skill1: clipSkill1,
      Skill2: clipSkill2,
      Ult: clipUlt,
      Death: clipDeath
    };
    return _sharedClips;
  }
  function markInstancedMatrixRange(mesh, activeCount) {
    mesh.count = activeCount;
    if (activeCount <= 0)
      return;
    const attr = mesh.instanceMatrix;
    if (typeof attr.clearUpdateRanges === "function") {
      attr.clearUpdateRanges();
      attr.addUpdateRange(0, activeCount * 16);
    }
    attr.needsUpdate = true;
  }

  class HeroRig {
    constructor(_scene, classId, team, isPlayer = false) {
      this.classId = classId;
      this.team = team;
      this.isPlayer = isPlayer;
      this.clsScale = HERO_CLASSES[classId] && HERO_CLASSES[classId].scale || 1;
      this.bones = [];
      for (let i = 0;i < BONE_SPEC.length; i++) {
        const spec = BONE_SPEC[i];
        const bone = new gr;
        bone.name = spec.name;
        bone.position.set(spec.pos[0], spec.pos[1], spec.pos[2]);
        this.bones.push(bone);
        if (spec.parent >= 0) {
          this.bones[spec.parent].add(bone);
        }
      }
      this.rootBone = this.bones[0];
      this.rootBone.updateMatrixWorld(true);
      this.skeleton = new to(this.bones);
      this.mixer = new bh(this.rootBone);
      const clips = getHeroAnimationClips();
      this.actions = {};
      const names = Object.keys(clips);
      for (let i = 0;i < names.length; i++) {
        const name = names[i];
        const act = this.mixer.clipAction(clips[name]);
        if (name !== "Idle" && name !== "Run") {
          act.setLoop(Rf, 1);
          act.clampWhenFinished = true;
        }
        this.actions[name] = act;
      }
      this.currentState = "Idle";
      this.actions.Idle.play();
      this.oneShotTimer = 0;
      this.mixer.update(0.001);
      this.rootBone.updateMatrixWorld(true);
      this.skeleton.update();
    }
    rebuildClass(newClassId) {
      if (newClassId === this.classId)
        return;
      this.classId = newClassId;
      this.clsScale = HERO_CLASSES[newClassId] && HERO_CLASSES[newClassId].scale || 1;
    }
    playState(stateName, durationHold = 0, timeScale = 1) {
      const next = this.actions[stateName];
      if (!next)
        return;
      if (this.currentState === stateName) {
        next.timeScale = timeScale;
        if (stateName !== "Idle" && stateName !== "Run" && durationHold > 0) {
          next.reset().play();
          this.oneShotTimer = durationHold;
        }
        return;
      }
      const prev = this.actions[this.currentState];
      this.currentState = stateName;
      next.reset();
      next.timeScale = timeScale;
      next.play();
      if (prev) {
        prev.crossFadeTo(next, 0.12, false);
      }
      if (durationHold > 0) {
        this.oneShotTimer = durationHold;
      }
    }
    stepSkeleton(hero, dt, viewerTeam, focusX, focusZ) {
      if (!hero.alive && this.currentState === "Death" && hero.respawnTimer < hero.respawnMax - 0.85) {
        return false;
      }
      const hiddenFromViewer = hero.inBush >= 0 && hero.team !== viewerTeam && !hero.revealedToEnemy;
      if (hiddenFromViewer && hero.alive) {
        return false;
      }
      if (!hero.alive) {
        if (this.currentState !== "Death") {
          this.oneShotTimer = 0;
          this.playState("Death", 0, 1);
        }
      } else {
        if (this.oneShotTimer > 0) {
          this.oneShotTimer = Math.max(0, this.oneShotTimer - dt);
        }
        if (this.oneShotTimer <= 0) {
          if (hero.moveSpeedCur > 0.35) {
            const rate = Math.max(0.75, Math.min(1.55, hero.moveSpeedCur / 6));
            this.playState("Run", 0, rate);
          } else {
            this.playState("Idle", 0, 1);
          }
        }
      }
      if (!this.isPlayer && (Math.abs(hero.x - focusX) > 25 || Math.abs(hero.z - focusZ) > 19)) {
        return false;
      }
      this.mixer.update(dt);
      this.rootBone.updateMatrixWorld(true);
      this.skeleton.update();
      return true;
    }
    dispose() {
      this.mixer.stopAllAction();
    }
  }
  var MAX_HERO_SLOTS = 20;
  var BONE_TEX_WIDTH = 72;
  var BONE_ROW_FLOATS = BONE_TEX_WIDTH * 4;
  var _hMat = new Ft;
  var _hPos = new w;
  var _hQuat = new Ue;
  var _hScale = new w;
  var _hEuler = new je;

  class BatchedHeroRenderer {
    constructor(scene) {
      this.scene = scene;
      this.boneAtlasData = new Float32Array(BONE_ROW_FLOATS * MAX_HERO_SLOTS);
      for (let s34 = 0;s34 < MAX_HERO_SLOTS; s34++) {
        const row = s34 * BONE_ROW_FLOATS;
        for (let b = 0;b < 17; b++) {
          const base = row + b * 16;
          this.boneAtlasData[base] = 1;
          this.boneAtlasData[base + 5] = 1;
          this.boneAtlasData[base + 10] = 1;
          this.boneAtlasData[base + 15] = 1;
        }
      }
      this.boneTexture = new ln(this.boneAtlasData, BONE_TEX_WIDTH, MAX_HERO_SLOTS, ke, qe);
      this.boneTexture.minFilter = Re;
      this.boneTexture.magFilter = Re;
      this.boneTexture.generateMipmaps = false;
      this.boneTexture.needsUpdate = true;
      this.material = createHokUnifiedHeroMaterial(this.boneTexture);
      this.heroMesh = null;
      this._rosterKey = "";
    }
    getInstancedMeshes() {
      return [];
    }
    syncRoster(heroes) {
      let key = "";
      const count = Math.min(heroes.length, MAX_HERO_SLOTS);
      for (let i = 0;i < count; i++) {
        key += heroes[i].classId + heroes[i].team + ",";
      }
      if (key === this._rosterKey && this.heroMesh)
        return;
      this._rosterKey = key;
      const geom = buildUnifiedRosterGeometry(heroes.slice(0, count));
      if (!this.heroMesh) {
        this.heroMesh = new _e(geom, this.material);
        this.heroMesh.frustumCulled = false;
        this.heroMesh.renderOrder = 2;
        this.heroMesh.matrixAutoUpdate = false;
        this.heroMesh.updateMatrix();
        this.scene.add(this.heroMesh);
      } else {
        const oldGeom = this.heroMesh.geometry;
        this.heroMesh.geometry = geom;
        if (oldGeom)
          oldGeom.dispose();
      }
    }
    update(heroes, dt, viewerTeam, focusX = 0, focusZ = 0) {
      this.syncRoster(heroes);
      const count = Math.min(heroes.length, MAX_HERO_SLOTS);
      let anyVisible = false;
      for (let i = 0;i < count; i++) {
        const h = heroes[i];
        const rig = h.rig;
        const row = i * BONE_ROW_FLOATS;
        const metaOff = row + 272;
        if (!rig.stepSkeleton(h, dt, viewerTeam, focusX, focusZ)) {
          this.boneAtlasData[metaOff + 2] = 0;
          continue;
        }
        anyVisible = true;
        this.boneAtlasData.set(rig.skeleton.boneMatrices, row);
        _hPos.set(h.x, h.groundY + h.airborneY, h.z);
        _hEuler.set(0, h.facing, 0);
        _hQuat.setFromEuler(_hEuler);
        _hScale.setScalar(rig.clsScale);
        _hMat.compose(_hPos, _hQuat, _hScale);
        this.boneAtlasData.set(_hMat.elements, row + 256);
        this.boneAtlasData[metaOff] = h.hitFlash > 0 ? 1 : 0;
        this.boneAtlasData[metaOff + 1] = h.alive && h.inBush >= 0 ? 0.46 : 1;
        this.boneAtlasData[metaOff + 2] = 1;
        this.boneAtlasData[metaOff + 3] = 0;
      }
      if (this.heroMesh) {
        this.heroMesh.visible = anyVisible;
      }
      if (anyVisible) {
        this.boneTexture.needsUpdate = true;
      }
    }
  }
  var MAX_GROUND_DECALS = 80;

  class BatchedBlobShadowRenderer {
    constructor(scene) {
      this.scene = scene;
      const geom = new Rs(2, 2);
      geom.rotateX(-Math.PI / 2);
      const mat = new tn({
        transparent: true,
        depthWrite: false,
        vertexShader: `
        varying vec2 vUv;
        varying float vKind;
        void main() {
          vUv = uv;
          vKind = instanceMatrix[0][3];
          vec3 objPos = mat3(instanceMatrix) * position + instanceMatrix[3].xyz;
          gl_Position = projectionMatrix * viewMatrix * (modelMatrix * vec4(objPos, 1.0));
        }
      `,
        fragmentShader: `
        varying vec2 vUv;
        varying float vKind;
        void main() {
          vec2 p = (vUv - 0.5) * 2.0;
          float r2 = dot(p, p);
          if (r2 > 1.0) discard;
          if (vKind < 0.5) {
            float alpha = smoothstep(1.0, 0.08, r2) * 0.44;
            gl_FragColor = vec4(0.02, 0.05, 0.09, alpha);
          } else if (vKind > 4.5) {
            float r = sqrt(r2);
            float ring = smoothstep(0.962, 0.978, r) * smoothstep(1.0, 0.990, r);
            if (ring < 0.01) discard;
            vec3 col = vKind < 5.5
              ? vec3(0.22, 0.74, 0.97)
              : (vKind < 6.5
                ? vec3(0.96, 0.62, 0.04)
                : (vKind < 7.5 ? vec3(1.0, 0.42, 0.21) : vec3(1.0, 0.18, 0.18)));
            gl_FragColor = vec4(col, ring * 0.34);
          } else {
            float r = sqrt(r2);
            float inner = vKind > 3.5 ? 0.82 : 0.80;
            float ring = smoothstep(inner - 0.04, inner + 0.02, r) * smoothstep(1.0, 0.94, r);
            if (ring < 0.01) discard;
            vec3 col = vKind < 1.5
              ? vec3(0.96, 0.83, 0.53)
              : (vKind < 2.5
                ? vec3(0.22, 0.74, 0.97)
                : (vKind < 3.5 ? vec3(0.96, 0.25, 0.37) : vec3(1.0, 0.30, 0.31)));
            float a = vKind > 3.5 ? 0.78 : 0.66;
            gl_FragColor = vec4(col, ring * a);
          }
        }
      `
      });
      this.mesh = new eo(geom, mat, MAX_GROUND_DECALS);
      this.mesh.count = 0;
      this.mesh.frustumCulled = false;
      this.mesh.renderOrder = 1;
      this.mesh.matrixAutoUpdate = false;
      this.mesh.updateMatrix();
      this.scene.add(this.mesh);
    }
    update(heroes, minions, structures, viewerTeam, focusX = 0, focusZ = 0, lockTarget = null, timeSec = 0) {
      let count = 0;
      _hQuat.identity();
      for (let i = 0;i < structures.length && count < MAX_GROUND_DECALS; i++) {
        const st = structures[i];
        if (!st.alive)
          continue;
        if (Math.abs(st.x - focusX) > 30 || Math.abs(st.z - focusZ) > 24)
          continue;
        const rad = st.kind === "crystal" ? 3.2 : 2.35;
        _hPos.set(st.x + 0.25, 0.045, st.z - 0.3);
        _hScale.set(rad, 1, rad * 0.88);
        _hMat.compose(_hPos, _hQuat, _hScale);
        _hMat.elements[3] = 0;
        this.mesh.setMatrixAt(count++, _hMat);
        if (count < MAX_GROUND_DECALS) {
          const hasHeroTarget = Boolean(st.lockedTarget && st.lockedTarget.isHero && st.lockedTarget.alive);
          const isEnemyStructure = st.team !== viewerTeam;
          const rKind = hasHeroTarget && st.lockedTarget.isPlayer ? 8 : st.lockedTarget && st.lockedTarget.alive ? isEnemyStructure ? 7 : 5 : isEnemyStructure ? 6 : 5;
          _hPos.set(st.x, 0.09, st.z);
          _hScale.set(st.range, 1, st.range);
          _hMat.compose(_hPos, _hQuat, _hScale);
          _hMat.elements[3] = rKind;
          this.mesh.setMatrixAt(count++, _hMat);
        }
      }
      for (let i = 0;i < heroes.length && count < MAX_GROUND_DECALS; i++) {
        const h = heroes[i];
        if (!h.alive)
          continue;
        if (h.inBush >= 0 && h.team !== viewerTeam && !h.revealedToEnemy)
          continue;
        if (!h.isPlayer && (Math.abs(h.x - focusX) > 25 || Math.abs(h.z - focusZ) > 19))
          continue;
        const clsScale = h.rig ? h.rig.clsScale : 1;
        const airShrink = Math.max(0.45, 1 - (h.airborneY || 0) * 0.18);
        const rad = 1.02 * clsScale * airShrink;
        _hPos.set(h.x + 0.18, h.groundY + 0.048, h.z - 0.22);
        _hScale.set(rad, 1, rad * 0.84);
        _hMat.compose(_hPos, _hQuat, _hScale);
        _hMat.elements[3] = 0;
        this.mesh.setMatrixAt(count++, _hMat);
        if (count < MAX_GROUND_DECALS) {
          const rScale = (h.isPlayer ? 1.08 : 0.86) * clsScale;
          _hPos.set(h.x, h.groundY + 0.065, h.z);
          _hScale.set(rScale, 1, rScale);
          _hMat.compose(_hPos, _hQuat, _hScale);
          _hMat.elements[3] = h.isPlayer ? 1 : h.team === 0 ? 2 : 3;
          this.mesh.setMatrixAt(count++, _hMat);
        }
      }
      if (lockTarget && lockTarget.alive && count < MAX_GROUND_DECALS) {
        const lr2 = (lockTarget.radius || 0.85) * (1.28 + 0.09 * Math.sin(timeSec * 9));
        _hPos.set(lockTarget.x, 0.24, lockTarget.z);
        _hScale.set(lr2, 1, lr2);
        _hMat.compose(_hPos, _hQuat, _hScale);
        _hMat.elements[3] = 4;
        this.mesh.setMatrixAt(count++, _hMat);
      }
      for (let i = 0;i < minions.length && count < MAX_GROUND_DECALS; i++) {
        const m = minions[i];
        if (!m.alive)
          continue;
        if (Math.abs(m.x - focusX) > 25 || Math.abs(m.z - focusZ) > 19)
          continue;
        _hPos.set(m.x + 0.12, m.groundY + 0.045, m.z - 0.15);
        _hScale.set(0.62, 1, 0.52);
        _hMat.compose(_hPos, _hQuat, _hScale);
        _hMat.elements[3] = 0;
        this.mesh.setMatrixAt(count++, _hMat);
      }
      markInstancedMatrixRange(this.mesh, count);
    }
  }
  var MAX_MINIONS_PER_BUCKET = 36;
  var _mMat = new Ft;
  var _mPos = new w;
  var _mQuat = new Ue;
  var _mScale = new w;
  var _mEuler = new je;
  function buildMinionGeometry(isCaster, team) {
    const isBlue = team === 0;
    const mainCol = isBlue ? 2450411 : 14427686;
    const accentCol = isBlue ? 3729663 : 16486972;
    const parts = [];
    if (!isCaster) {
      const body = new vr(0.24, 0.22, 0.62, 6);
      body.translate(0, 0.48, 0);
      parts.push(tagColoredPart(body, mainCol));
      const head = new Ni(0.24, 0.24, 0.24);
      head.translate(0, 0.92, 0);
      parts.push(tagColoredPart(head, 15847336));
      const helm = new yr(0.26, 0.24, 6);
      helm.translate(0, 1.12, 0);
      parts.push(tagColoredPart(helm, 15911275));
      const shield = new Ni(0.1, 0.52, 0.42);
      shield.translate(-0.29, 0.54, 0.14);
      parts.push(tagColoredPart(shield, accentCol));
      const sword = new Ni(0.08, 0.08, 0.68);
      sword.translate(0.28, 0.52, 0.34);
      parts.push(tagColoredPart(sword, 14870768));
    } else {
      const robe = new yr(0.32, 0.92, 6);
      robe.translate(0, 0.46, 0);
      parts.push(tagColoredPart(robe, mainCol));
      const hood = new yr(0.22, 0.44, 6);
      hood.rotateX(-0.2);
      hood.translate(0, 1.08, -0.03);
      parts.push(tagColoredPart(hood, 15911275));
      const staff = new vr(0.03, 0.03, 1.05, 5);
      staff.rotateX(0.25);
      staff.translate(0.26, 0.66, 0.18);
      parts.push(tagColoredPart(staff, 9741240));
      const orb = new Rr(0.13, 0);
      orb.translate(0.26, 1.18, 0.31);
      parts.push(tagColoredPart(orb, accentCol));
    }
    return mergeGeometries(parts);
  }
  function buildDualTeamMinionGeometry(isCaster) {
    const gBlue = buildMinionGeometry(isCaster, 0);
    const gRed = buildMinionGeometry(isCaster, 1);
    gBlue.setAttribute("aColorRed", gRed.attributes.color);
    return gBlue;
  }

  class BatchedMinionRenderer {
    constructor(scene) {
      this.scene = scene;
      const mat = createHokDualTeamInstancedMaterial({
        specPower: 22,
        specStrength: 0.28
      });
      this.buckets = {
        melee: new eo(buildDualTeamMinionGeometry(false), mat, MAX_MINIONS_PER_BUCKET),
        mage: new eo(buildDualTeamMinionGeometry(true), mat, MAX_MINIONS_PER_BUCKET)
      };
      const keys = Object.keys(this.buckets);
      for (let i = 0;i < keys.length; i++) {
        const m = this.buckets[keys[i]];
        m.count = 0;
        m.frustumCulled = false;
        m.matrixAutoUpdate = false;
        m.updateMatrix();
        this.scene.add(m);
      }
      this.clock = 0;
    }
    getInstancedMeshes() {
      return [this.buckets.melee, this.buckets.mage];
    }
    update(minions, dt, focusX = 0, focusZ = 0) {
      this.clock += dt;
      let cM = 0;
      let cC = 0;
      for (let i = 0;i < minions.length; i++) {
        const m = minions[i];
        if (!m.alive)
          continue;
        if (Math.abs(m.x - focusX) > 25 || Math.abs(m.z - focusZ) > 19)
          continue;
        const strideBob = m.moving ? Math.abs(Math.sin(this.clock * 11 + m.id)) * 0.11 : 0;
        const atkPitch = m.attackAnim > 0 ? Math.sin(m.attackAnim * Math.PI * 4) * 0.38 : 0;
        _mPos.set(m.x, m.groundY + strideBob + (m.airborneY || 0), m.z);
        _mEuler.set(atkPitch, m.facing, 0, "YXZ");
        _mQuat.setFromEuler(_mEuler);
        _mScale.set(1, 1, 1);
        _mMat.compose(_mPos, _mQuat, _mScale);
        _mMat.elements[3] = m.team === 1 ? 1 : 0;
        if (!m.isCaster && cM < MAX_MINIONS_PER_BUCKET) {
          this.buckets.melee.setMatrixAt(cM++, _mMat);
        } else if (m.isCaster && cC < MAX_MINIONS_PER_BUCKET) {
          this.buckets.mage.setMatrixAt(cC++, _mMat);
        }
      }
      markInstancedMatrixRange(this.buckets.melee, cM);
      markInstancedMatrixRange(this.buckets.mage, cC);
    }
  }

  // apps/moba-3d/src/gameplay/skills.js
  var CLASS_SKILLS = {
    warrior: {
      s1: {
        name: "苍龙破",
        cd: 5,
        aimMode: "arrow",
        maxRange: 9.5,
        width: 1.35,
        baseDmg: 270,
        atkRatio: 1.15,
        color: 3729663,
        projSpeed: 21,
        pierce: true
      },
      s2: {
        name: "龙影突",
        cd: 7.5,
        aimMode: "dash",
        maxRange: 6.4,
        aoeRadius: 2.85,
        baseDmg: 225,
        atkRatio: 0.95,
        slowPct: 0.38,
        slowDur: 2,
        shield: 260,
        color: 2282478
      },
      s3: {
        name: "天降星陨",
        cd: 15,
        aimMode: "aoe",
        maxRange: 9.2,
        aoeRadius: 4.35,
        baseDmg: 480,
        atkRatio: 1.65,
        knockupDur: 0.78,
        leapToTarget: true,
        color: 16110727
      }
    },
    assassin: {
      s1: {
        name: "影袭刃",
        cd: 4.4,
        aimMode: "arrow",
        maxRange: 8.8,
        width: 1.1,
        baseDmg: 295,
        atkRatio: 1.25,
        color: 12616956,
        projSpeed: 24.5,
        pierce: true
      },
      s2: {
        name: "瞬狱步",
        cd: 6.2,
        aimMode: "dash",
        maxRange: 7.4,
        aoeRadius: 2.6,
        baseDmg: 255,
        atkRatio: 1.1,
        slowPct: 0.35,
        slowDur: 1.6,
        shield: 180,
        color: 11032055
      },
      s3: {
        name: "幻影天诛",
        cd: 14.5,
        aimMode: "aoe",
        maxRange: 8.8,
        aoeRadius: 3.9,
        baseDmg: 540,
        atkRatio: 1.8,
        knockupDur: 0.62,
        leapToTarget: true,
        color: 15235577
      }
    },
    mage: {
      s1: {
        name: "玄冰魄",
        cd: 4.2,
        aimMode: "arrow",
        maxRange: 10.8,
        width: 1.35,
        baseDmg: 310,
        atkRatio: 1.3,
        color: 3718648,
        projSpeed: 19.5,
        pierce: false
      },
      s2: {
        name: "霜华闪",
        cd: 8,
        aimMode: "dash",
        maxRange: 5.8,
        aoeRadius: 3.1,
        baseDmg: 240,
        atkRatio: 1,
        slowPct: 0.48,
        slowDur: 2.4,
        shield: 290,
        color: 8246268
      },
      s3: {
        name: "九天星暴",
        cd: 15.5,
        aimMode: "aoe",
        maxRange: 11,
        aoeRadius: 4.7,
        baseDmg: 530,
        atkRatio: 1.75,
        knockupDur: 0.75,
        leapToTarget: false,
        color: 3729663
      }
    },
    marksman: {
      s1: {
        name: "穿云箭",
        cd: 4.5,
        aimMode: "arrow",
        maxRange: 11.5,
        width: 1.15,
        baseDmg: 285,
        atkRatio: 1.25,
        color: 16486972,
        projSpeed: 26,
        pierce: true
      },
      s2: {
        name: "流火跃",
        cd: 7.8,
        aimMode: "dash",
        maxRange: 6,
        aoeRadius: 2.7,
        baseDmg: 210,
        atkRatio: 0.9,
        slowPct: 0.35,
        slowDur: 1.8,
        shield: 210,
        color: 16347926
      },
      s3: {
        name: "烈焰箭雨",
        cd: 15,
        aimMode: "aoe",
        maxRange: 11.4,
        aoeRadius: 4.5,
        baseDmg: 495,
        atkRatio: 1.65,
        knockupDur: 0.55,
        leapToTarget: false,
        color: 16436245
      }
    },
    tank: {
      s1: {
        name: "震地波",
        cd: 5.2,
        aimMode: "arrow",
        maxRange: 8.2,
        width: 1.55,
        baseDmg: 245,
        atkRatio: 0.95,
        color: 16498468,
        projSpeed: 18,
        pierce: true
      },
      s2: {
        name: "玄武冲锋",
        cd: 7.2,
        aimMode: "dash",
        maxRange: 6.2,
        aoeRadius: 3.2,
        baseDmg: 235,
        atkRatio: 0.85,
        slowPct: 0.45,
        slowDur: 2.2,
        shield: 520,
        color: 16096779
      },
      s3: {
        name: "不动天罡",
        cd: 16,
        aimMode: "aoe",
        maxRange: 8.2,
        aoeRadius: 4.6,
        baseDmg: 440,
        atkRatio: 1.35,
        knockupDur: 1.05,
        leapToTarget: true,
        color: 16110727
      }
    }
  };
  var SUMMONER_SPELLS = {
    flash: {
      id: "flash",
      name: "闪现",
      cd: 25,
      dist: 6.2
    },
    heal: {
      id: "heal",
      name: "治疗",
      cd: 22,
      healBase: 480,
      healLevel: 38,
      speedBoostDur: 2
    },
    recall: {
      id: "recall",
      name: "回城",
      cd: 6,
      channelDur: 3.5
    }
  };
  function getSkillSpec(classId, slotKey) {
    const kit = CLASS_SKILLS[classId] || CLASS_SKILLS.warrior;
    return kit[slotKey];
  }

  // apps/moba-3d/src/gameplay/ai.js
  function updateHeroAI(hero, world, dt) {
    if (!hero.alive || hero.isPlayer || hero.stunTimer > 0)
      return;
    hero.aiThinkTimer -= dt;
    const teamDir = hero.team === 0 ? 1 : -1;
    const myFountain = FOUNTAIN_DEFS[hero.team];
    const hpPct = hero.hp / hero.maxHp;
    let inDangerTower = null;
    for (let i = 0;i < world.structures.length; i++) {
      const st = world.structures[i];
      if (!st.alive || st.team === hero.team)
        continue;
      const dist = Math.hypot(hero.x - st.x, hero.z - st.z);
      if (dist < st.range + 0.65) {
        if (st.lockedTarget === hero || countAlliedMinionsNearStructure(world, hero.team, st) === 0) {
          inDangerTower = st;
          break;
        }
      }
    }
    const distToFountain = Math.hypot(hero.x - myFountain.x, hero.z - myFountain.z);
    if (hpPct < 0.26 || hero.aiState === "Retreat" && hpPct < 0.85 && distToFountain < 14) {
      hero.aiState = "Retreat";
      if (hpPct < 0.35 && hero.cdHeal <= 0) {
        world.castHeal(hero);
      }
      const rx2 = myFountain.x - hero.x;
      const rz = myFountain.z - hero.z;
      const rl2 = Math.hypot(rx2, rz);
      if (rl2 > 1.5) {
        const dx2 = rx2 / rl2;
        const dz = rz / rl2;
        if (hpPct < 0.22 && hero.cdS2 <= 0) {
          world.castSkill(hero, "s2", dx2, dz, 5.8);
        }
        hero.moveInputX = dx2;
        hero.moveInputZ = dz;
      } else {
        hero.moveInputX = 0;
        hero.moveInputZ = 0;
      }
      return;
    }
    if (inDangerTower) {
      hero.aiState = "AvoidTower";
      const awayX = -teamDir;
      const targetX = inDangerTower.x + awayX * (inDangerTower.range + 2.2);
      const targetZ = laneCenterZ(targetX) + hero.laneOffsetZ * 0.5;
      const dx2 = targetX - hero.x;
      const dz = targetZ - hero.z;
      const dl2 = Math.hypot(dx2, dz) || 1;
      hero.moveInputX = dx2 / dl2;
      hero.moveInputZ = dz / dl2;
      return;
    }
    const enemyHero = world.findBestVisibleEnemyHero(hero, 13);
    const isRanged = hero.classId === "mage" || hero.classId === "marksman";
    if (enemyHero) {
      const dx2 = enemyHero.x - hero.x;
      const dz = enemyHero.z - hero.z;
      const dist = Math.hypot(dx2, dz) || 0.01;
      const nx2 = dx2 / dist;
      const nz = dz / dist;
      const chaseX = hero.x + nx2 * 2.5;
      const chaseZ = hero.z + nz * 2.5;
      const wouldDiveUnsafe = isPointInsideUnescortedEnemyTower(world, hero.team, chaseX, chaseZ);
      if (hero.aiSkillLock <= 0) {
        const s34 = getSkillSpec(hero.classId, "s3");
        const s1 = getSkillSpec(hero.classId, "s1");
        const s210 = getSkillSpec(hero.classId, "s2");
        if (hero.cdS3 <= 0 && dist <= s34.maxRange && (enemyHero.hp / enemyHero.maxHp < 0.68 || world.countEnemyHeroesNear(hero.team, enemyHero.x, enemyHero.z, 4.5) >= 2) && (!s34.leapToTarget || !wouldDiveUnsafe)) {
          world.castSkill(hero, "s3", nx2, nz, Math.min(dist, s34.maxRange));
          hero.aiSkillLock = 0.55;
          return;
        }
        if (hero.cdS1 <= 0 && dist <= s1.maxRange * 0.94) {
          world.castSkill(hero, "s1", nx2, nz, dist);
          hero.aiSkillLock = 0.45;
        } else if (hero.cdS2 <= 0 && !isRanged && dist <= s210.maxRange + 1.4 && dist > 2 && !wouldDiveUnsafe) {
          world.castSkill(hero, "s2", nx2, nz, Math.min(dist, s210.maxRange));
          hero.aiSkillLock = 0.48;
        } else if (hero.cdS2 <= 0 && isRanged && dist < 3.6) {
          world.castSkill(hero, "s2", -nx2, -nz, 5.2);
          hero.aiSkillLock = 0.45;
        }
      }
      if (isRanged) {
        hero.aiState = "KiteStrafe";
        const desired = hero.attackRange * 0.84;
        if (dist < desired - 1.8) {
          hero.moveInputX = -nx2 * 0.85 - nz * 0.35 * hero.strafeSign;
          hero.moveInputZ = -nz * 0.85 + nx2 * 0.35 * hero.strafeSign;
        } else if (dist > hero.attackRange * 0.94 && !wouldDiveUnsafe) {
          hero.moveInputX = nx2;
          hero.moveInputZ = nz;
        } else {
          hero.moveInputX = -nz * 0.55 * hero.strafeSign;
          hero.moveInputZ = nx2 * 0.55 * hero.strafeSign;
          if (hero.cdAtk <= 0)
            world.performBasicAttack(hero, enemyHero);
        }
        if (dist <= hero.attackRange && hero.cdAtk <= 0) {
          world.performBasicAttack(hero, enemyHero);
        }
        return;
      } else {
        hero.aiState = "EngageHero";
        if (dist > hero.attackRange * 0.86) {
          if (!wouldDiveUnsafe) {
            hero.moveInputX = nx2 - nz * 0.18 * hero.strafeSign;
            hero.moveInputZ = nz + nx2 * 0.18 * hero.strafeSign;
          } else {
            hero.moveInputX = 0;
            hero.moveInputZ = 0;
          }
        } else {
          hero.moveInputX = -nz * 0.32 * hero.strafeSign;
          hero.moveInputZ = nx2 * 0.32 * hero.strafeSign;
          if (hero.cdAtk <= 0)
            world.performBasicAttack(hero, enemyHero);
        }
        return;
      }
    }
    hero.aiState = "PushLane";
    const laneTarget = world.findNearestLaneTarget(hero, 11.5);
    if (laneTarget) {
      const isStruct = Boolean(laneTarget.isStructure);
      if (isStruct && countAlliedMinionsNearStructure(world, hero.team, laneTarget) === 0) {
        const holdX = laneTarget.x - teamDir * (laneTarget.range + 1.8);
        const holdZ = laneCenterZ(holdX) + hero.laneOffsetZ;
        const hx2 = holdX - hero.x;
        const hz = holdZ - hero.z;
        const hl2 = Math.hypot(hx2, hz);
        if (hl2 > 0.8) {
          hero.moveInputX = hx2 / hl2;
          hero.moveInputZ = hz / hl2;
        } else {
          hero.moveInputX = 0;
          hero.moveInputZ = 0;
        }
        return;
      }
      const dx2 = laneTarget.x - hero.x;
      const dz = laneTarget.z - hero.z;
      const dist = Math.hypot(dx2, dz) || 0.01;
      const stopDist = hero.attackRange * 0.86 + (laneTarget.radius || 0.5);
      if (dist > stopDist) {
        hero.moveInputX = dx2 / dist;
        hero.moveInputZ = dz / dist;
      } else {
        hero.moveInputX = 0;
        hero.moveInputZ = 0;
        if (hero.cdAtk <= 0) {
          world.performBasicAttack(hero, laneTarget);
        }
        if (!isStruct && hero.cdS1 <= 0 && hero.aiSkillLock <= 0) {
          world.castSkill(hero, "s1", dx2 / dist, dz / dist, dist);
          hero.aiSkillLock = 0.8;
        }
      }
      return;
    }
    const goalX = teamDir * 44;
    const wpX = Math.max(-46, Math.min(46, hero.x + teamDir * 9));
    const wpZ = laneCenterZ(wpX) + hero.laneOffsetZ;
    if (Math.abs(goalX - hero.x) > 3) {
      const dx2 = wpX - hero.x;
      const dz = wpZ - hero.z;
      const dl2 = Math.hypot(dx2, dz) || 1;
      hero.moveInputX = dx2 / dl2;
      hero.moveInputZ = dz / dl2;
    } else {
      hero.moveInputX = 0;
      hero.moveInputZ = 0;
    }
  }
  function updateMinionAI(minion, world, dt) {
    if (!minion.alive)
      return;
    if (minion.attackAnim > 0) {
      minion.attackAnim = Math.max(0, minion.attackAnim - dt);
    }
    if (minion.cdAtk > 0) {
      minion.cdAtk = Math.max(0, minion.cdAtk - dt);
    }
    if (minion.airborneTimer > 0) {
      minion.moving = false;
      return;
    }
    const target = world.findMinionTarget(minion, 8.5);
    const teamDir = minion.team === 0 ? 1 : -1;
    if (target) {
      const dx3 = target.x - minion.x;
      const dz2 = target.z - minion.z;
      const dist = Math.hypot(dx3, dz2) || 0.01;
      const reach = minion.attackRange + (target.radius || 0.5);
      minion.facing = Math.atan2(dx3, dz2);
      if (dist > reach) {
        minion.moving = true;
        minion.x += dx3 / dist * minion.moveSpeed * dt;
        minion.z += dz2 / dist * minion.moveSpeed * dt;
      } else {
        minion.moving = false;
        if (minion.cdAtk <= 0) {
          minion.cdAtk = minion.isCaster ? 1.25 : 1.05;
          minion.attackAnim = 0.25;
          world.performMinionAttack(minion, target);
        }
      }
      return;
    }
    const nextX = Math.max(-46, Math.min(46, minion.x + teamDir * 6));
    const nextZ = laneCenterZ(nextX) + minion.laneSlotZ;
    const dx2 = nextX - minion.x;
    const dz = nextZ - minion.z;
    const dl2 = Math.hypot(dx2, dz) || 1;
    minion.moving = true;
    minion.facing = Math.atan2(dx2, dz);
    minion.x += dx2 / dl2 * minion.moveSpeed * dt;
    minion.z += dz / dl2 * minion.moveSpeed * dt;
  }
  function countAlliedMinionsNearStructure(world, team, st) {
    let count = 0;
    const r2 = (st.range + 0.5) * (st.range + 0.5);
    for (let i = 0;i < world.minions.length; i++) {
      const m = world.minions[i];
      if (!m.alive || m.team !== team)
        continue;
      const dx2 = m.x - st.x;
      const dz = m.z - st.z;
      if (dx2 * dx2 + dz * dz <= r2)
        count++;
    }
    return count;
  }
  function isPointInsideUnescortedEnemyTower(world, myTeam, px2, pz) {
    for (let i = 0;i < world.structures.length; i++) {
      const st = world.structures[i];
      if (!st.alive || st.team === myTeam)
        continue;
      const d = Math.hypot(px2 - st.x, pz - st.z);
      if (d < st.range + 0.4 && countAlliedMinionsNearStructure(world, myTeam, st) === 0) {
        return true;
      }
    }
    return false;
  }

  // apps/moba-3d/src/gameplay/combat.js
  var MAX_PROJECTILES = 96;
  var MAX_DELAYED_STRIKES = 28;
  var MAX_MINION_POOL = 96;
  var MULTIKILL_TITLES = [
    "",
    "击杀敌方英雄！",
    "二连击破 DOUBLE KILL!",
    "三连决胜 TRIPLE KILL!",
    "四连超凡 QUADRA KILL!",
    "五连绝世 PENTA KILL!"
  ];

  class CombatWorld {
    constructor(scene, arena, vfx, sfx, hud) {
      this.scene = scene;
      this.arena = arena;
      this.vfx = vfx;
      this.sfx = sfx;
      this.hud = hud;
      this.teamSize = 5;
      this.matchTime = 0;
      this.waveTimer = 1.5;
      this.waveCount = 0;
      this.firstBloodTaken = false;
      this.matchResult = null;
      this.blueKills = 0;
      this.redKills = 0;
      this.heroes = [];
      this.player = null;
      this.playerClassIdx = 0;
      this.structures = [];
      this.minions = [];
      this._nextMinionId = 1;
      for (let i = 0;i < MAX_MINION_POOL; i++) {
        this.minions.push({
          id: 0,
          active: false,
          alive: false,
          isMinion: true,
          isCaster: false,
          team: 0,
          x: 0,
          z: 0,
          groundY: 0,
          airborneY: 0,
          airborneVel: 0,
          airborneTimer: 0,
          facing: 0,
          radius: 0.48,
          moveSpeed: 3.9,
          attackRange: 1.45,
          hp: 450,
          maxHp: 450,
          atk: 45,
          armor: 15,
          cdAtk: 0,
          attackAnim: 0,
          moving: false,
          laneSlotZ: 0
        });
      }
      this.heroRenderer = new BatchedHeroRenderer(this.scene);
      this.minionRenderer = new BatchedMinionRenderer(this.scene);
      this.blobShadows = new BatchedBlobShadowRenderer(this.scene);
      this.projectiles = [];
      for (let i = 0;i < MAX_PROJECTILES; i++) {
        this.projectiles.push({
          active: false,
          kind: "bolt",
          team: 0,
          owner: null,
          homingTarget: null,
          x: 0,
          y: 1,
          z: 0,
          vx: 0,
          vy: 0,
          vz: 0,
          speed: 18,
          radius: 0.45,
          dmg: 100,
          pierce: false,
          hitMask: 0,
          age: 0,
          maxAge: 1.2,
          roll: 0,
          color: 3729663
        });
      }
      this.delayedStrikes = [];
      for (let i = 0;i < MAX_DELAYED_STRIKES; i++) {
        this.delayedStrikes.push({
          active: false,
          timer: 0,
          team: 0,
          caster: null,
          x: 0,
          z: 0,
          radius: 4,
          dmg: 300,
          knockupDur: 0,
          shake: 0,
          color: 16110727
        });
      }
      this.initMatch(5, "warrior");
    }
    initMatch(teamSize = this.teamSize, playerClassId = CLASS_ORDER[this.playerClassIdx]) {
      for (let i = 0;i < this.heroes.length; i++) {
        this.heroes[i].rig.dispose();
      }
      this.heroes.length = 0;
      this.teamSize = teamSize;
      this.matchTime = 0;
      this.waveTimer = 1.2;
      this.waveCount = 0;
      this.firstBloodTaken = false;
      this.matchResult = null;
      this.blueKills = 0;
      this.redKills = 0;
      for (let i = 0;i < this.minions.length; i++) {
        this.minions[i].active = false;
        this.minions[i].alive = false;
      }
      for (let i = 0;i < this.projectiles.length; i++) {
        this.projectiles[i].active = false;
      }
      for (let i = 0;i < this.delayedStrikes.length; i++) {
        this.delayedStrikes[i].active = false;
      }
      this.structures.length = 0;
      for (let i = 0;i < STRUCTURE_DEFS.length; i++) {
        const d = STRUCTURE_DEFS[i];
        this.structures.push({
          ...d,
          isStructure: true,
          alive: true,
          hp: d.maxHp,
          cdAtk: 0,
          lockedTarget: null,
          aggroLockTimer: 0
        });
      }
      this.playerClassIdx = Math.max(0, CLASS_ORDER.indexOf(playerClassId));
      for (let team = 0;team <= 1; team++) {
        const f = FOUNTAIN_DEFS[team];
        const teamDir = team === 0 ? 1 : -1;
        for (let slot = 0;slot < teamSize; slot++) {
          const isPlayer = team === 0 && slot === 0;
          const clsId = isPlayer ? playerClassId : CLASS_ORDER[slot % CLASS_ORDER.length];
          const cls = HERO_CLASSES[clsId];
          const forwardStart = isPlayer ? 17.5 : 14.5 + slot % 5 * 1.9;
          const lateral = (slot % 5 - 2) * 1.65;
          const sx2 = f.x + teamDir * forwardStart;
          const sz = laneCenterZ(sx2) + lateral;
          const rig = new HeroRig(this.scene, clsId, team, isPlayer);
          const hero = {
            id: team * 100 + slot + 1,
            isHero: true,
            isPlayer,
            team,
            slot,
            classId: clsId,
            name: isPlayer ? cls.title : (team === 0 ? "蓝·" : "红·") + cls.role + (slot >= 5 ? "II" : ""),
            rig,
            x: sx2,
            z: sz,
            groundY: 0,
            airborneY: 0,
            airborneVel: 0,
            facing: team === 0 ? Math.PI * 0.5 : -Math.PI * 0.5,
            radius: 0.72,
            alive: true,
            level: 1,
            xp: 0,
            xpNext: 120,
            gold: 300,
            kills: 0,
            deaths: 0,
            assists: 0,
            multiKillCount: 0,
            multiKillWindow: 0,
            maxHp: cls.maxHp,
            hp: cls.maxHp,
            shield: 0,
            shieldTimer: 0,
            maxMp: 600,
            mp: 600,
            atk: cls.atk,
            armor: cls.armor,
            critRate: cls.critRate,
            baseMoveSpeed: cls.moveSpeed,
            attackRange: cls.attackRange,
            attackCue: cls.attackCue,
            moveInputX: 0,
            moveInputZ: 0,
            moveSpeedCur: 0,
            attackCombo: 0,
            cdAtk: 0,
            cdS1: 0,
            cdS2: 0,
            cdS3: isPlayer ? 0 : 4 + slot % 5 * 2.4,
            cdFlash: 0,
            cdHeal: 0,
            cdRecall: 0,
            stunTimer: 0,
            slowTimer: 0,
            slowPct: 0,
            speedBoostTimer: 0,
            dashTimer: 0,
            dashVx: 0,
            dashVz: 0,
            dashGhostTick: 0,
            recallChannel: 0,
            hitFlash: 0,
            inBush: -1,
            revealTimer: 0,
            revealedToEnemy: false,
            lastDamagedByHero: null,
            aiState: "PushLane",
            aiThinkTimer: slot * 0.08,
            aiSkillLock: 0,
            laneOffsetZ: lateral * 0.75,
            strafeSign: slot % 2 === 0 ? 1 : -1,
            respawnTimer: 0,
            respawnMax: 6
          };
          this.heroes.push(hero);
          if (isPlayer)
            this.player = hero;
        }
      }
      this.spawnMinionWave();
    }
    toggleStressMode() {
      const nextSize = this.teamSize === 5 ? 10 : 5;
      const clsId = CLASS_ORDER[this.playerClassIdx];
      this.initMatch(nextSize, clsId);
      if (this.hud) {
        this.hud.pushBanner(nextSize === 10 ? "10v10 极限团战压测开启！" : "5v5 王者峡谷标准团战", "#38e8ff", 1.8);
      }
      return nextSize;
    }
    cyclePlayerClass() {
      this.playerClassIdx = (this.playerClassIdx + 1) % CLASS_ORDER.length;
      const nextId = CLASS_ORDER[this.playerClassIdx];
      const cls = HERO_CLASSES[nextId];
      const p = this.player;
      if (!p)
        return nextId;
      p.classId = nextId;
      p.name = cls.title;
      p.rig.rebuildClass(nextId);
      const hpRatio = p.alive ? p.hp / p.maxHp : 1;
      const lvBonus = p.level - 1;
      p.maxHp = cls.maxHp + lvBonus * 235;
      p.hp = Math.max(1, Math.round(p.maxHp * hpRatio));
      p.atk = cls.atk + lvBonus * 18;
      p.armor = cls.armor + lvBonus * 9;
      p.critRate = cls.critRate;
      p.baseMoveSpeed = cls.moveSpeed;
      p.attackRange = cls.attackRange;
      p.attackCue = cls.attackCue;
      p.cdS1 = 0;
      p.cdS2 = 0;
      p.cdS3 = 0;
      this.vfx.spawnLightPillar(p.x, p.z, 1, 9, 3729663, 0.42);
      this.sfx.play("level_up");
      if (this.hud) {
        this.hud.pushBanner("切换英雄 · " + cls.title + " (" + cls.role + ")", "#f5d487", 1.5);
      }
      return nextId;
    }
    spawnMinionWave() {
      this.waveCount++;
      for (let team = 0;team <= 1; team++) {
        const teamDir = team === 0 ? 1 : -1;
        const baseX = team === 0 ? -41.5 : 41.5;
        for (let k = 0;k < 4; k++) {
          const isCaster = k === 3;
          const m = this._allocMinion();
          if (!m)
            break;
          const backOffset = isCaster ? -2.4 : -(k * 1.15);
          const slotZ = isCaster ? 0 : (k - 1) * 1.25;
          const mx2 = baseX + teamDir * backOffset;
          const mz = laneCenterZ(mx2) + slotZ;
          const waveScale = 1 + Math.min(8, this.waveCount - 1) * 0.06;
          m.id = this._nextMinionId++;
          m.active = true;
          m.alive = true;
          m.isCaster = isCaster;
          m.team = team;
          m.x = mx2;
          m.z = mz;
          m.groundY = 0;
          m.airborneY = 0;
          m.airborneVel = 0;
          m.airborneTimer = 0;
          m.facing = team === 0 ? Math.PI * 0.5 : -Math.PI * 0.5;
          m.radius = isCaster ? 0.44 : 0.5;
          m.moveSpeed = 4.15;
          m.attackRange = isCaster ? 6.4 : 1.45;
          m.maxHp = Math.round((isCaster ? 460 : 720) * waveScale);
          m.hp = m.maxHp;
          m.atk = Math.round((isCaster ? 68 : 46) * waveScale);
          m.armor = isCaster ? 12 : 26;
          m.cdAtk = 0;
          m.attackAnim = 0;
          m.moving = true;
          m.laneSlotZ = slotZ;
        }
      }
    }
    _allocMinion() {
      for (let i = 0;i < this.minions.length; i++) {
        if (!this.minions[i].alive)
          return this.minions[i];
      }
      return null;
    }
    _allocProjectile() {
      for (let i = 0;i < this.projectiles.length; i++) {
        if (!this.projectiles[i].active)
          return this.projectiles[i];
      }
      return null;
    }
    _allocDelayedStrike() {
      for (let i = 0;i < this.delayedStrikes.length; i++) {
        if (!this.delayedStrikes[i].active)
          return this.delayedStrikes[i];
      }
      return null;
    }
    isUnitVisibleToTeam(unit, viewerTeam) {
      if (!unit.alive)
        return false;
      if (unit.team === viewerTeam)
        return true;
      if (!unit.isHero)
        return true;
      if (unit.inBush < 0)
        return true;
      return unit.revealedToEnemy;
    }
    findPlayerSmartTarget(maxSearchRange) {
      const p = this.player;
      if (!p || !p.alive)
        return null;
      const range = maxSearchRange || Math.max(4.6, p.attackRange + 1.8);
      let bestHero = null;
      let bestHeroScore = 1e9;
      for (let i = 0;i < this.heroes.length; i++) {
        const h = this.heroes[i];
        if (!h.alive || h.team === p.team || !this.isUnitVisibleToTeam(h, p.team))
          continue;
        const d = Math.hypot(h.x - p.x, h.z - p.z);
        if (d <= range) {
          const score = h.hp / h.maxHp * 10 + d * 0.35;
          if (score < bestHeroScore) {
            bestHeroScore = score;
            bestHero = h;
          }
        }
      }
      if (bestHero)
        return bestHero;
      let bestMinion = null;
      let bestMinionD = range;
      for (let i = 0;i < this.minions.length; i++) {
        const m = this.minions[i];
        if (!m.alive || m.team === p.team)
          continue;
        const d = Math.hypot(m.x - p.x, m.z - p.z);
        if (d <= bestMinionD) {
          bestMinionD = d;
          bestMinion = m;
        }
      }
      if (bestMinion)
        return bestMinion;
      let bestStruct = null;
      let bestStructD = range + 1.8;
      for (let i = 0;i < this.structures.length; i++) {
        const st = this.structures[i];
        if (!st.alive || st.team === p.team || !this.isStructureVulnerable(st))
          continue;
        const d = Math.hypot(st.x - p.x, st.z - p.z);
        if (d <= bestStructD) {
          bestStructD = d;
          bestStruct = st;
        }
      }
      return bestStruct;
    }
    isStructureVulnerable(st) {
      if (st.kind === "tower")
        return true;
      for (let i = 0;i < this.structures.length; i++) {
        const other = this.structures[i];
        if (other.team === st.team && other.kind === "tower" && other.alive) {
          return false;
        }
      }
      return true;
    }
    findBestVisibleEnemyHero(seeker, radius) {
      let best = null;
      let bestScore = 1e9;
      for (let i = 0;i < this.heroes.length; i++) {
        const h = this.heroes[i];
        if (!h.alive || h.team === seeker.team || !this.isUnitVisibleToTeam(h, seeker.team))
          continue;
        const d = Math.hypot(h.x - seeker.x, h.z - seeker.z);
        if (d <= radius) {
          const score = h.hp / h.maxHp * 8 + d * 0.45;
          if (score < bestScore) {
            bestScore = score;
            best = h;
          }
        }
      }
      return best;
    }
    countEnemyHeroesNear(myTeam, x, z, radius) {
      let c = 0;
      const r2 = radius * radius;
      for (let i = 0;i < this.heroes.length; i++) {
        const h = this.heroes[i];
        if (!h.alive || h.team === myTeam)
          continue;
        const dx2 = h.x - x;
        const dz = h.z - z;
        if (dx2 * dx2 + dz * dz <= r2)
          c++;
      }
      return c;
    }
    findNearestLaneTarget(seeker, radius) {
      let best = null;
      let bestD = radius;
      for (let i = 0;i < this.minions.length; i++) {
        const m = this.minions[i];
        if (!m.alive || m.team === seeker.team)
          continue;
        const d = Math.hypot(m.x - seeker.x, m.z - seeker.z);
        if (d < bestD) {
          bestD = d;
          best = m;
        }
      }
      if (best)
        return best;
      for (let i = 0;i < this.structures.length; i++) {
        const st = this.structures[i];
        if (!st.alive || st.team === seeker.team || !this.isStructureVulnerable(st))
          continue;
        const d = Math.hypot(st.x - seeker.x, st.z - seeker.z);
        if (d < bestD + 2.5) {
          bestD = d;
          best = st;
        }
      }
      return best;
    }
    findMinionTarget(minion, radius) {
      let bestM = null;
      let bestMD = radius;
      for (let i = 0;i < this.minions.length; i++) {
        const m = this.minions[i];
        if (!m.alive || m.team === minion.team)
          continue;
        const d = Math.hypot(m.x - minion.x, m.z - minion.z);
        if (d < bestMD) {
          bestMD = d;
          bestM = m;
        }
      }
      if (bestM)
        return bestM;
      for (let i = 0;i < this.structures.length; i++) {
        const st = this.structures[i];
        if (!st.alive || st.team === minion.team || !this.isStructureVulnerable(st))
          continue;
        const d = Math.hypot(st.x - minion.x, st.z - minion.z);
        if (d < radius + 1.5)
          return st;
      }
      let bestH = null;
      let bestHD = radius * 0.85;
      for (let i = 0;i < this.heroes.length; i++) {
        const h = this.heroes[i];
        if (!h.alive || h.team === minion.team || !this.isUnitVisibleToTeam(h, minion.team))
          continue;
        const d = Math.hypot(h.x - minion.x, h.z - minion.z);
        if (d < bestHD) {
          bestHD = d;
          bestH = h;
        }
      }
      return bestH;
    }
    _soundAtten(x, z) {
      if (!this.player)
        return 0.6;
      const d = Math.hypot(x - this.player.x, z - this.player.z);
      if (d < 6)
        return 1;
      if (d > 26)
        return 0;
      return 1 - (d - 6) / 24;
    }
    performBasicAttack(hero, explicitTarget) {
      if (!hero.alive || hero.cdAtk > 0 || hero.stunTimer > 0 || this.matchResult)
        return false;
      let target = explicitTarget;
      if (!target || !target.alive) {
        target = hero.isPlayer ? this.findPlayerSmartTarget(hero.attackRange + 2.8) : this.findBestVisibleEnemyHero(hero, hero.attackRange + 1.2) || this.findNearestLaneTarget(hero, hero.attackRange + 1.5);
      }
      const isRanged = hero.classId === "mage" || hero.classId === "marksman";
      if (target && target.alive) {
        const dx2 = target.x - hero.x;
        const dz = target.z - hero.z;
        const dist = Math.hypot(dx2, dz) || 0.01;
        const reach = hero.attackRange + (target.radius || 0.6);
        if (dist > reach) {
          if (hero.isPlayer && dist <= reach + 2.6) {
            hero.facing = Math.atan2(dx2, dz);
            const step = Math.min(1.35, dist - reach + 0.25);
            hero.x += dx2 / dist * step;
            hero.z += dz / dist * step;
          } else if (!hero.isPlayer) {
            return false;
          }
        }
        hero.facing = Math.atan2(dx2, dz);
      }
      hero.recallChannel = 0;
      hero.revealTimer = 1.15;
      hero.cdAtk = hero.classId === "marksman" ? 0.52 : hero.classId === "assassin" ? 0.58 : 0.68;
      hero.attackCombo = (hero.attackCombo + 1) % 2;
      hero.rig.playState(hero.attackCombo === 0 ? "Attack1" : "Attack2", 0.38, 1.15);
      const atten = this._soundAtten(hero.x, hero.z);
      if (atten > 0.2)
        this.sfx.play(hero.attackCue, atten);
      const fxDirX = Math.sin(hero.facing);
      const fxDirZ = Math.cos(hero.facing);
      if (isRanged) {
        const pr2 = this._allocProjectile();
        if (pr2) {
          pr2.active = true;
          pr2.kind = hero.classId === "mage" ? "orb" : "bolt";
          pr2.team = hero.team;
          pr2.owner = hero;
          pr2.homingTarget = target && target.alive ? target : null;
          pr2.x = hero.x + fxDirX * 0.8;
          pr2.y = 1.35;
          pr2.z = hero.z + fxDirZ * 0.8;
          pr2.speed = hero.classId === "marksman" ? 24 : 19.5;
          pr2.vx = fxDirX * pr2.speed;
          pr2.vz = fxDirZ * pr2.speed;
          pr2.radius = 0.45;
          pr2.dmg = hero.atk;
          pr2.pierce = false;
          pr2.hitMask = 0;
          pr2.age = 0;
          pr2.maxAge = 0.62;
          pr2.roll = 0;
          pr2.color = hero.classId === "mage" ? 3729663 : 16486972;
        }
      } else {
        const slashCol = hero.team === 0 ? 3729663 : 16734815;
        this.vfx.spawnSlash(hero.x + fxDirX * 0.9, 1.15, hero.z + fxDirZ * 0.9, hero.facing, 1.85, slashCol, 0.22, hero.attackCombo === 0 ? 4.5 : -4.5, hero.attackCombo === 0 ? 0.22 : -0.22);
        if (target && target.alive && Math.hypot(target.x - hero.x, target.z - hero.z) <= hero.attackRange + (target.radius || 0.6) + 0.6) {
          this.applyDamage(hero, target, hero.atk, true);
        } else {
          this._damageFrontalCone(hero, hero.attackRange + 0.7, 1.35, hero.atk, true);
        }
      }
      return true;
    }
    performMinionAttack(minion, target) {
      if (!target || !target.alive)
        return;
      if (!minion.isCaster) {
        this.applyDamage(minion, target, minion.atk, false);
      } else {
        const pr2 = this._allocProjectile();
        if (!pr2)
          return;
        const dx2 = target.x - minion.x;
        const dz = target.z - minion.z;
        const dl2 = Math.hypot(dx2, dz) || 1;
        pr2.active = true;
        pr2.kind = "orb";
        pr2.team = minion.team;
        pr2.owner = minion;
        pr2.homingTarget = target;
        pr2.x = minion.x;
        pr2.y = 1.1;
        pr2.z = minion.z;
        pr2.speed = 15.5;
        pr2.vx = dx2 / dl2 * pr2.speed;
        pr2.vz = dz / dl2 * pr2.speed;
        pr2.radius = 0.35;
        pr2.dmg = minion.atk;
        pr2.pierce = false;
        pr2.hitMask = 0;
        pr2.age = 0;
        pr2.maxAge = 0.75;
        pr2.roll = 0;
        pr2.color = minion.team === 0 ? 6333946 : 16281969;
      }
    }
    castSkill(hero, slotKey, dirX, dirZ, aimDist) {
      if (!hero.alive || hero.stunTimer > 0 || this.matchResult)
        return false;
      const spec = getSkillSpec(hero.classId, slotKey);
      if (!spec)
        return false;
      if (slotKey === "s1" && hero.cdS1 > 0)
        return false;
      if (slotKey === "s2" && hero.cdS2 > 0)
        return false;
      if (slotKey === "s3" && hero.cdS3 > 0)
        return false;
      let nx2 = dirX;
      let nz = dirZ;
      let len = Math.hypot(nx2, nz);
      let targetDist = aimDist;
      if (len < 0.05) {
        const autoT = this.findBestVisibleEnemyHero(hero, spec.maxRange + 1.5) || this.findNearestLaneTarget(hero, spec.maxRange);
        if (autoT) {
          const dx2 = autoT.x - hero.x;
          const dz = autoT.z - hero.z;
          const dl2 = Math.hypot(dx2, dz) || 1;
          nx2 = dx2 / dl2;
          nz = dz / dl2;
          targetDist = Math.min(spec.maxRange, dl2);
        } else {
          nx2 = Math.sin(hero.facing);
          nz = Math.cos(hero.facing);
          targetDist = spec.maxRange * 0.75;
        }
      } else {
        nx2 /= len;
        nz /= len;
        if (targetDist === undefined || targetDist <= 0)
          targetDist = spec.maxRange * 0.85;
      }
      targetDist = Math.min(spec.maxRange, Math.max(0.5, targetDist));
      hero.facing = Math.atan2(nx2, nz);
      hero.recallChannel = 0;
      hero.revealTimer = 1.3;
      const lvScale = 1 + (hero.level - 1) * 0.075;
      const totalDmg = Math.round(spec.baseDmg * lvScale + hero.atk * spec.atkRatio);
      const atten = this._soundAtten(hero.x, hero.z);
      if (slotKey === "s1") {
        hero.cdS1 = spec.cd;
        hero.rig.playState("Skill1", 0.45, 1.05);
        if (atten > 0.2)
          this.sfx.play("skill1", atten);
        this.vfx.spawnSlash(hero.x + nx2 * 1.1, 1.2, hero.z + nz * 1.1, hero.facing, 2.2, spec.color, 0.26, 0, 0);
        const pr2 = this._allocProjectile();
        if (pr2) {
          pr2.active = true;
          pr2.kind = "wave";
          pr2.team = hero.team;
          pr2.owner = hero;
          pr2.homingTarget = null;
          pr2.x = hero.x + nx2 * 1;
          pr2.y = 1.15;
          pr2.z = hero.z + nz * 1;
          pr2.speed = spec.projSpeed;
          pr2.vx = nx2 * pr2.speed;
          pr2.vz = nz * pr2.speed;
          pr2.radius = spec.width * 0.85;
          pr2.dmg = totalDmg;
          pr2.pierce = spec.pierce;
          pr2.hitMask = 0;
          pr2.age = 0;
          pr2.maxAge = spec.maxRange / pr2.speed;
          pr2.roll = 0;
          pr2.color = spec.color;
        }
        return true;
      }
      if (slotKey === "s2") {
        hero.cdS2 = spec.cd;
        hero.rig.playState("Skill2", 0.44, 1.1);
        if (atten > 0.2)
          this.sfx.play("skill2_dash", atten);
        if (spec.shield > 0) {
          hero.shield = Math.round(spec.shield * lvScale);
          hero.shieldTimer = 3.2;
        }
        const dashDur = 0.2;
        const actualDist = Math.max(2, targetDist);
        hero.dashTimer = dashDur;
        hero.dashVx = nx2 * actualDist / dashDur;
        hero.dashVz = nz * actualDist / dashDur;
        hero.dashGhostTick = 0;
        this.vfx.spawnDashGhost(hero.x, hero.groundY, hero.z, hero.facing, 1.05, spec.color);
        const ds2 = this._allocDelayedStrike();
        if (ds2) {
          ds2.active = true;
          ds2.timer = dashDur;
          ds2.team = hero.team;
          ds2.caster = hero;
          ds2.x = hero.x + nx2 * actualDist;
          ds2.z = hero.z + nz * actualDist;
          ds2.radius = spec.aoeRadius;
          ds2.dmg = totalDmg;
          ds2.knockupDur = 0;
          ds2.slowPct = spec.slowPct;
          ds2.slowDur = spec.slowDur;
          ds2.followCaster = true;
          ds2.shake = hero.isPlayer ? 0.24 : 0;
          ds2.color = spec.color;
        }
        return true;
      }
      if (slotKey === "s3") {
        hero.cdS3 = spec.cd;
        hero.rig.playState("Ult", 0.7, 1);
        if (atten > 0.15)
          this.sfx.play("ult_starfall", atten);
        const landX = Math.max(-56, Math.min(56, hero.x + nx2 * targetDist));
        const landZ = Math.max(-30, Math.min(30, hero.z + nz * targetDist));
        if (spec.leapToTarget) {
          const leapDur = 0.32;
          hero.dashTimer = leapDur;
          hero.dashVx = (landX - hero.x) / leapDur;
          hero.dashVz = (landZ - hero.z) / leapDur;
          hero.dashGhostTick = 0.04;
        }
        this.vfx.spawnBaguaCircle(landX, landZ, spec.aoeRadius * 1.06, spec.color, 1.35, 2.8);
        this.vfx.spawnLightPillar(landX, landZ, 1.25, 15, spec.color, 0.58, 0.22);
        for (let k = 0;k < 4; k++) {
          const ang = k * Math.PI / 2 + 0.4;
          const px2 = landX + Math.cos(ang) * (spec.aoeRadius * 0.58);
          const pz = landZ + Math.sin(ang) * (spec.aoeRadius * 0.58);
          this.vfx.spawnLightPillar(px2, pz, 0.72, 12.5, 3729663, 0.48, 0.12 + k * 0.06);
        }
        const ds2 = this._allocDelayedStrike();
        if (ds2) {
          ds2.active = true;
          ds2.timer = 0.3;
          ds2.team = hero.team;
          ds2.caster = hero;
          ds2.x = landX;
          ds2.z = landZ;
          ds2.radius = spec.aoeRadius;
          ds2.dmg = totalDmg;
          ds2.knockupDur = spec.knockupDur;
          ds2.slowPct = 0.3;
          ds2.slowDur = 1.5;
          ds2.followCaster = false;
          ds2.shake = hero.isPlayer ? 0.62 : this._soundAtten(landX, landZ) > 0.6 ? 0.28 : 0;
          ds2.color = spec.color;
        }
        return true;
      }
      return false;
    }
    castFlash(hero, dirX, dirZ) {
      if (!hero || !hero.alive || hero.cdFlash > 0 || hero.stunTimer > 0 || this.matchResult)
        return false;
      hero.cdFlash = SUMMONER_SPELLS.flash.cd;
      hero.recallChannel = 0;
      let nx2 = dirX;
      let nz = dirZ;
      const len = Math.hypot(nx2, nz);
      if (len > 0.1) {
        nx2 /= len;
        nz /= len;
      } else {
        nx2 = Math.sin(hero.facing);
        nz = Math.cos(hero.facing);
      }
      this.vfx.spawnLightPillar(hero.x, hero.z, 0.7, 7, 16436245, 0.32, 0);
      this.vfx.spawnBurst(hero.x, 1, hero.z, 10, 16436245, 5.5, 1);
      hero.x = Math.max(-56, Math.min(56, hero.x + nx2 * SUMMONER_SPELLS.flash.dist));
      hero.z = Math.max(-30, Math.min(30, hero.z + nz * SUMMONER_SPELLS.flash.dist));
      hero.facing = Math.atan2(nx2, nz);
      this._clampToPlayableBounds(hero);
      this.vfx.spawnLightPillar(hero.x, hero.z, 0.85, 8.5, 16707722, 0.38, 0);
      this.vfx.spawnBurst(hero.x, 1, hero.z, 12, 16707722, 6.2, 1.1);
      this.sfx.play("flash", this._soundAtten(hero.x, hero.z));
      return true;
    }
    castHeal(hero) {
      if (!hero || !hero.alive || hero.cdHeal > 0 || this.matchResult)
        return false;
      hero.cdHeal = SUMMONER_SPELLS.heal.cd;
      const amount = SUMMONER_SPELLS.heal.healBase + hero.level * SUMMONER_SPELLS.heal.healLevel;
      for (let i = 0;i < this.heroes.length; i++) {
        const ally = this.heroes[i];
        if (!ally.alive || ally.team !== hero.team)
          continue;
        if (Math.hypot(ally.x - hero.x, ally.z - hero.z) <= 7) {
          const gain = ally === hero ? amount : Math.round(amount * 0.65);
          ally.hp = Math.min(ally.maxHp, ally.hp + gain);
          ally.speedBoostTimer = SUMMONER_SPELLS.heal.speedBoostDur;
          if (this.hud && (ally === this.player || hero === this.player)) {
            this.hud.spawnFloatingText(ally.x, 2.2, ally.z, "+" + gain, "#4ade80", false);
          }
        }
      }
      this.vfx.spawnBaguaCircle(hero.x, hero.z, 3.2, 4906624, 0.75, 2);
      this.vfx.spawnBurst(hero.x, 1, hero.z, 10, 4906624, 4.5, 0.9);
      this.sfx.play("heal", this._soundAtten(hero.x, hero.z));
      return true;
    }
    startRecall(hero) {
      if (!hero || !hero.alive || hero.cdRecall > 0 || hero.recallChannel > 0 || this.matchResult)
        return false;
      hero.cdRecall = SUMMONER_SPELLS.recall.cd;
      hero.recallChannel = SUMMONER_SPELLS.recall.channelDur;
      this.vfx.spawnBaguaCircle(hero.x, hero.z, 2.1, 3718648, SUMMONER_SPELLS.recall.channelDur, 3.2);
      this.vfx.spawnLightPillar(hero.x, hero.z, 0.85, 11, 3718648, SUMMONER_SPELLS.recall.channelDur, 0);
      this.sfx.play("recall", 1);
      return true;
    }
    applyDamage(attacker, victim, rawDmg, canCrit = false, forceCrit = false) {
      if (!victim || !victim.alive || this.matchResult)
        return 0;
      let isCrit = forceCrit;
      if (!isCrit && canCrit && attacker && attacker.critRate) {
        isCrit = Math.random() < attacker.critRate;
      }
      const critMult = isCrit ? 1.75 : 1;
      const armor = victim.armor || (victim.isStructure ? 110 : 20);
      const mitigation = 100 / (100 + Math.max(0, armor));
      let finalDmg = Math.max(12, Math.round(rawDmg * critMult * mitigation));
      if (victim.isStructure && !this.isStructureVulnerable(victim)) {
        return 0;
      }
      if (victim.isHero) {
        victim.recallChannel = 0;
        victim.hitFlash = 0.11;
        if (attacker && attacker.isHero) {
          victim.lastDamagedByHero = attacker;
          this._checkTowerAggroTransfer(attacker, victim);
        }
      }
      if (victim.shield && victim.shield > 0) {
        if (victim.shield >= finalDmg) {
          victim.shield -= finalDmg;
          finalDmg = 0;
        } else {
          finalDmg -= victim.shield;
          victim.shield = 0;
        }
      }
      victim.hp = Math.max(0, victim.hp - finalDmg);
      const nearPlayer = this.player && Math.hypot(victim.x - this.player.x, victim.z - this.player.z) < 22;
      if (nearPlayer && finalDmg > 0) {
        this.vfx.spawnBurst(victim.x, 1.15 + (victim.airborneY || 0), victim.z, isCrit ? 9 : 4, isCrit ? 16436245 : attacker && attacker.team === 0 ? 3729663 : 16734815, isCrit ? 6.4 : 4.2, isCrit ? 1.15 : 0.8);
        if (this.hud && (attacker === this.player || victim === this.player)) {
          const qDmg = Math.max(10, Math.round(finalDmg / 5) * 5);
          const txt = isCrit ? "暴击" + qDmg : String(qDmg);
          const col = victim === this.player ? "#ff4d4f" : isCrit ? "#facc15" : "#f8fafc";
          this.hud.spawnFloatingText(victim.x, 2 + (victim.airborneY || 0), victim.z, txt, col, isCrit);
        }
        if (isCrit && attacker === this.player) {
          this.sfx.play("hit_crit", 1);
        } else if (attacker === this.player || victim === this.player) {
          this.sfx.play("hit_soft", 0.85);
        }
      }
      if (victim.hp <= 0) {
        this._handleUnitDeath(attacker, victim);
      }
      return finalDmg;
    }
    _checkTowerAggroTransfer(attackerHero, victimHero) {
      for (let i = 0;i < this.structures.length; i++) {
        const st = this.structures[i];
        if (!st.alive || st.team !== victimHero.team)
          continue;
        const distAttacker = Math.hypot(attackerHero.x - st.x, attackerHero.z - st.z);
        if (distAttacker <= st.range) {
          const wasLocked = st.lockedTarget === attackerHero;
          st.lockedTarget = attackerHero;
          st.aggroLockTimer = 3.2;
          if (!wasLocked && attackerHero.isPlayer) {
            this.sfx.play("tower_warn", 1);
            if (this.hud) {
              this.hud.pushBanner("防御塔已锁定你！迅速撤离！", "#ff4d4f", 1.3);
            }
          }
        }
      }
    }
    _handleUnitDeath(killer, victim) {
      victim.alive = false;
      if (victim.isMinion) {
        this.vfx.spawnBurst(victim.x, 0.8, victim.z, 7, victim.team === 0 ? 3718648 : 16281969, 4.5, 0.85);
        for (let i = 0;i < this.heroes.length; i++) {
          const h = this.heroes[i];
          if (!h.alive || h.team === victim.team)
            continue;
          if (Math.hypot(h.x - victim.x, h.z - victim.z) <= 13.5) {
            const goldGain = killer === h ? 48 : 26;
            h.gold += goldGain;
            this._grantHeroXp(h, 46);
            if (killer === h && h.isPlayer && this.hud) {
              this.hud.spawnFloatingText(victim.x, 1.6, victim.z, "+" + goldGain + "G", "#fbbf24", false);
            }
          }
        }
        return;
      }
      if (victim.isStructure) {
        this.vfx.spawnBaguaCircle(victim.x, victim.z, 4.8, 16096779, 1.4, 1.8);
        this.vfx.spawnLightPillar(victim.x, victim.z, 1.6, 16, 16436245, 0.9, 0);
        this.vfx.spawnBurst(victim.x, 2, victim.z, 26, 16436245, 8.5, 1.4);
        if (victim.kind === "crystal") {
          const playerWon = victim.team !== (this.player ? this.player.team : 0);
          this.matchResult = playerWon ? "victory" : "defeat";
          this.sfx.play(playerWon ? "victory" : "defeat", 1);
          if (this.hud) {
            this.hud.pushBanner(playerWon ? "胜利 VICTORY · 敌方水晶已摧毁！" : "失败 DEFEAT · 己方水晶陷落", playerWon ? "#f5d487" : "#ff4d4f", 6);
          }
        } else {
          this.sfx.play("kill_fanfare", 1);
          if (this.hud) {
            const msg = victim.team === 0 ? "己方外塔被摧毁！" : "摧毁敌方中路外塔！全队 +150G";
            this.hud.pushBanner(msg, victim.team === 0 ? "#ff6b6b" : "#f5d487", 2.4);
          }
          for (let i = 0;i < this.heroes.length; i++) {
            const h = this.heroes[i];
            if (h.team !== victim.team) {
              h.gold += 150;
              this._grantHeroXp(h, 110);
            }
          }
        }
        return;
      }
      if (victim.isHero) {
        victim.deaths++;
        victim.respawnMax = Math.min(14, 5 + victim.level * 0.55);
        victim.respawnTimer = victim.respawnMax;
        victim.shield = 0;
        victim.dashTimer = 0;
        victim.airborneY = 0;
        victim.stunTimer = 0;
        this.vfx.spawnBurst(victim.x, 1.2, victim.z, 16, victim.team === 0 ? 3718648 : 16007006, 6.8, 1.2);
        const heroKiller = killer && killer.isHero ? killer : victim.lastDamagedByHero;
        if (victim.team === 1)
          this.blueKills++;
        else
          this.redKills++;
        for (let i = 0;i < this.heroes.length; i++) {
          const h = this.heroes[i];
          if (h.team === victim.team || !h.alive)
            continue;
          if (h === heroKiller)
            continue;
          if (Math.hypot(h.x - victim.x, h.z - victim.z) <= 15) {
            h.assists++;
            h.gold += 95;
            this._grantHeroXp(h, 90);
          }
        }
        if (heroKiller) {
          heroKiller.kills++;
          heroKiller.gold += 220;
          this._grantHeroXp(heroKiller, 165);
          if (heroKiller.multiKillWindow > 0) {
            heroKiller.multiKillCount = Math.min(5, heroKiller.multiKillCount + 1);
          } else {
            heroKiller.multiKillCount = 1;
          }
          heroKiller.multiKillWindow = 8.5;
          let title = MULTIKILL_TITLES[heroKiller.multiKillCount] || MULTIKILL_TITLES[5];
          if (!this.firstBloodTaken) {
            this.firstBloodTaken = true;
            title = "第一滴血 FIRST BLOOD!";
          }
          this.sfx.play("kill_fanfare", 1);
          if (this.hud) {
            const col = heroKiller.team === 0 ? "#f5d487" : "#ff6b6b";
            this.hud.pushKillFeed(heroKiller.name, victim.name, heroKiller.team === 0);
            if (heroKiller.isPlayer || victim.isPlayer || heroKiller.multiKillCount >= 2 || title.indexOf("第一滴血") >= 0) {
              this.hud.pushBanner(heroKiller.name + " · " + title, col, 2.2);
            }
          }
        }
        let anyAlive = false;
        for (let i = 0;i < this.heroes.length; i++) {
          if (this.heroes[i].team === victim.team && this.heroes[i].alive) {
            anyAlive = true;
            break;
          }
        }
        if (!anyAlive && this.hud) {
          this.hud.pushBanner("团灭 ACED!", victim.team === 1 ? "#38e8ff" : "#ff4d4f", 2.5);
        }
      }
    }
    _grantHeroXp(hero, amount) {
      if (hero.level >= 15)
        return;
      hero.xp += amount;
      while (hero.level < 15 && hero.xp >= hero.xpNext) {
        hero.xp -= hero.xpNext;
        hero.level++;
        hero.xpNext = Math.round(120 + (hero.level - 1) * 65);
        hero.maxHp += 235;
        hero.hp = Math.min(hero.maxHp, hero.hp + 310);
        hero.atk += 18;
        hero.armor += 9;
        if (hero.isPlayer) {
          this.vfx.spawnLightPillar(hero.x, hero.z, 0.95, 10, 16110727, 0.55, 0);
          this.vfx.spawnBaguaCircle(hero.x, hero.z, 2.4, 16110727, 0.65, 3);
          this.sfx.play("level_up", 1);
          if (this.hud) {
            this.hud.spawnFloatingText(hero.x, 2.5, hero.z, "LV." + hero.level + " 升级!", "#f5d487", true);
          }
        }
      }
    }
    _damageFrontalCone(attacker, range, halfAngleRad, dmg, canCrit) {
      const fx2 = Math.sin(attacker.facing);
      const fz = Math.cos(attacker.facing);
      const cosThresh = Math.cos(halfAngleRad);
      for (let i = 0;i < this.heroes.length; i++) {
        const h = this.heroes[i];
        if (!h.alive || h.team === attacker.team)
          continue;
        const dx2 = h.x - attacker.x;
        const dz = h.z - attacker.z;
        const d = Math.hypot(dx2, dz);
        if (d <= range + h.radius && (d < 0.5 || (dx2 * fx2 + dz * fz) / d >= cosThresh)) {
          this.applyDamage(attacker, h, dmg, canCrit);
        }
      }
      for (let i = 0;i < this.minions.length; i++) {
        const m = this.minions[i];
        if (!m.alive || m.team === attacker.team)
          continue;
        const dx2 = m.x - attacker.x;
        const dz = m.z - attacker.z;
        const d = Math.hypot(dx2, dz);
        if (d <= range + m.radius && (d < 0.5 || (dx2 * fx2 + dz * fz) / d >= cosThresh)) {
          this.applyDamage(attacker, m, dmg, false);
        }
      }
    }
    step(dt, renderer) {
      if (this.matchResult)
        return;
      this.matchTime += dt;
      this.waveTimer -= dt;
      if (this.waveTimer <= 0) {
        this.waveTimer = 12;
        this.spawnMinionWave();
      }
      for (let b = 0;b < this.arena.bushes.length; b++) {
        this.arena.bushes[b].allyOccupied = 0;
      }
      const playerTeam = this.player ? this.player.team : 0;
      for (let i = 0;i < this.heroes.length; i++) {
        const h = this.heroes[i];
        if (!h.alive) {
          h.respawnTimer -= dt;
          if (h.respawnTimer <= 0) {
            const f = FOUNTAIN_DEFS[h.team];
            h.alive = true;
            h.hp = h.maxHp;
            h.mp = h.maxMp;
            h.x = f.x + (h.team === 0 ? 2.2 : -2.2);
            h.z = f.z + (h.slot % 5 - 2) * 1.1;
            h.airborneY = 0;
            h.stunTimer = 0;
            h.lastDamagedByHero = null;
            h.rig.playState("Idle", 0, 1);
            this.vfx.spawnLightPillar(h.x, h.z, 0.85, 9, h.team === 0 ? 3729663 : 16007006, 0.45, 0);
          }
          continue;
        }
        if (h.cdAtk > 0)
          h.cdAtk = Math.max(0, h.cdAtk - dt);
        if (h.cdS1 > 0)
          h.cdS1 = Math.max(0, h.cdS1 - dt);
        if (h.cdS2 > 0)
          h.cdS2 = Math.max(0, h.cdS2 - dt);
        if (h.cdS3 > 0)
          h.cdS3 = Math.max(0, h.cdS3 - dt);
        if (h.cdFlash > 0)
          h.cdFlash = Math.max(0, h.cdFlash - dt);
        if (h.cdHeal > 0)
          h.cdHeal = Math.max(0, h.cdHeal - dt);
        if (h.cdRecall > 0)
          h.cdRecall = Math.max(0, h.cdRecall - dt);
        if (h.aiSkillLock > 0)
          h.aiSkillLock = Math.max(0, h.aiSkillLock - dt);
        if (h.hitFlash > 0)
          h.hitFlash = Math.max(0, h.hitFlash - dt);
        if (h.multiKillWindow > 0) {
          h.multiKillWindow = Math.max(0, h.multiKillWindow - dt);
          if (h.multiKillWindow === 0)
            h.multiKillCount = 0;
        }
        if (h.shieldTimer > 0) {
          h.shieldTimer -= dt;
          if (h.shieldTimer <= 0)
            h.shield = 0;
        }
        if (h.slowTimer > 0)
          h.slowTimer = Math.max(0, h.slowTimer - dt);
        if (h.speedBoostTimer > 0)
          h.speedBoostTimer = Math.max(0, h.speedBoostTimer - dt);
        if (h.revealTimer > 0)
          h.revealTimer = Math.max(0, h.revealTimer - dt);
        const myFountain = FOUNTAIN_DEFS[h.team];
        if (Math.hypot(h.x - myFountain.x, h.z - myFountain.z) <= myFountain.radius) {
          if (h.hp < h.maxHp) {
            h.hp = Math.min(h.maxHp, h.hp + Math.round(h.maxHp * 0.22 * dt));
          }
        }
        if (h.recallChannel > 0) {
          if (Math.hypot(h.moveInputX, h.moveInputZ) > 0.18 || h.dashTimer > 0) {
            h.recallChannel = 0;
          } else {
            h.recallChannel -= dt;
            if (h.recallChannel <= 0) {
              h.recallChannel = 0;
              h.x = myFountain.x + (h.team === 0 ? 1.5 : -1.5);
              h.z = myFountain.z;
              h.hp = h.maxHp;
              this.vfx.spawnLightPillar(h.x, h.z, 1.1, 11, 3729663, 0.5, 0);
              this.sfx.play("heal", 1);
            }
          }
        }
        if (h.airborneY > 0 || h.airborneVel !== 0) {
          h.airborneY += h.airborneVel * dt;
          h.airborneVel -= 24 * dt;
          if (h.airborneY <= 0) {
            h.airborneY = 0;
            h.airborneVel = 0;
          }
        }
        if (h.stunTimer > 0) {
          h.stunTimer = Math.max(0, h.stunTimer - dt);
          h.moveSpeedCur = 0;
        } else if (h.dashTimer > 0) {
          h.dashTimer -= dt;
          h.x += h.dashVx * dt;
          h.z += h.dashVz * dt;
          h.moveSpeedCur = Math.hypot(h.dashVx, h.dashVz);
          h.dashGhostTick -= dt;
          if (h.dashGhostTick <= 0) {
            h.dashGhostTick = 0.055;
            this.vfx.spawnDashGhost(h.x, h.groundY, h.z, h.facing, 1.05, h.team === 0 ? 3729663 : 16007006);
          }
        } else {
          if (!h.isPlayer) {
            updateHeroAI(h, this, dt);
          }
          const inLen = Math.min(1, Math.hypot(h.moveInputX, h.moveInputZ));
          if (inLen > 0.08) {
            let spd = h.baseMoveSpeed * inLen;
            if (h.slowTimer > 0)
              spd *= 1 - h.slowPct;
            if (h.speedBoostTimer > 0)
              spd *= 1.26;
            const mx2 = h.moveInputX / (inLen || 1) * spd;
            const mz = h.moveInputZ / (inLen || 1) * spd;
            h.x += mx2 * dt;
            h.z += mz * dt;
            h.moveSpeedCur = spd;
            const targetYaw = Math.atan2(mx2, mz);
            h.facing = lerpAngle(h.facing, targetYaw, 1 - Math.exp(-16 * dt));
          } else {
            h.moveSpeedCur = 0;
          }
        }
        this._clampToPlayableBounds(h);
        h.groundY = Math.max(-0.22, this.arena.terrainHeightAt(h.x, h.z));
        h.inBush = this.arena.findBushAt(h.x, h.z);
        if (h.inBush >= 0 && h.team === playerTeam) {
          this.arena.bushes[h.inBush].allyOccupied = 1;
        }
      }
      for (let i = 0;i < this.heroes.length; i++) {
        const h = this.heroes[i];
        if (!h.alive || h.inBush < 0) {
          h.revealedToEnemy = true;
          continue;
        }
        let enemyInSameBush = false;
        for (let j = 0;j < this.heroes.length; j++) {
          const o = this.heroes[j];
          if (o.alive && o.team !== h.team && o.inBush === h.inBush) {
            enemyInSameBush = true;
            break;
          }
        }
        h.revealedToEnemy = h.revealTimer > 0 || enemyInSameBush;
      }
      for (let i = 0;i < this.minions.length; i++) {
        const m = this.minions[i];
        if (!m.alive)
          continue;
        if (m.airborneTimer > 0)
          m.airborneTimer = Math.max(0, m.airborneTimer - dt);
        if (m.airborneY > 0 || m.airborneVel !== 0) {
          m.airborneY += m.airborneVel * dt;
          m.airborneVel -= 24 * dt;
          if (m.airborneY <= 0) {
            m.airborneY = 0;
            m.airborneVel = 0;
          }
        }
        updateMinionAI(m, this, dt);
        this._clampToPlayableBounds(m);
        m.groundY = Math.max(-0.22, this.arena.terrainHeightAt(m.x, m.z));
      }
      this._resolveCollisions();
      for (let i = 0;i < this.structures.length; i++) {
        const st = this.structures[i];
        if (!st.alive)
          continue;
        if (st.cdAtk > 0)
          st.cdAtk = Math.max(0, st.cdAtk - dt);
        if (st.aggroLockTimer > 0)
          st.aggroLockTimer = Math.max(0, st.aggroLockTimer - dt);
        if (st.lockedTarget) {
          const t = st.lockedTarget;
          const d = Math.hypot(t.x - st.x, t.z - st.z);
          if (!t.alive || d > st.range || !this.isUnitVisibleToTeam(t, st.team)) {
            st.lockedTarget = null;
            st.aggroLockTimer = 0;
          } else if (t.isHero && st.aggroLockTimer <= 0) {
            const minionCand = this._findNearestEnemyMinionInStructure(st);
            if (minionCand)
              st.lockedTarget = minionCand;
          }
        }
        if (!st.lockedTarget) {
          st.lockedTarget = this._findNearestEnemyMinionInStructure(st) || this._findNearestEnemyHeroInStructure(st);
          if (st.lockedTarget && st.lockedTarget.isPlayer) {
            this.sfx.play("tower_warn", 1);
          }
        }
        if (st.lockedTarget && st.cdAtk <= 0) {
          st.cdAtk = 1.28;
          const pr2 = this._allocProjectile();
          if (pr2) {
            pr2.active = true;
            pr2.kind = "tower";
            pr2.team = st.team;
            pr2.owner = st;
            pr2.homingTarget = st.lockedTarget;
            pr2.x = st.x;
            pr2.y = st.kind === "crystal" ? 3.25 : 4.45;
            pr2.z = st.z;
            pr2.speed = 18.5;
            const dx2 = st.lockedTarget.x - st.x;
            const dz = st.lockedTarget.z - st.z;
            const dl2 = Math.hypot(dx2, dz) || 1;
            pr2.vx = dx2 / dl2 * pr2.speed;
            pr2.vz = dz / dl2 * pr2.speed;
            pr2.radius = 0.55;
            pr2.dmg = st.atk;
            pr2.pierce = false;
            pr2.hitMask = 0;
            pr2.age = 0;
            pr2.maxAge = 1.3;
            pr2.roll = 0;
            pr2.color = st.team === 0 ? 3729663 : 16729402;
          }
          this.sfx.play("tower_shot", this._soundAtten(st.x, st.z));
        }
      }
      this._stepProjectiles(dt);
      this._stepDelayedStrikes(dt, renderer);
    }
    _findNearestEnemyMinionInStructure(st) {
      let best = null;
      let bestD = st.range;
      for (let i = 0;i < this.minions.length; i++) {
        const m = this.minions[i];
        if (!m.alive || m.team === st.team)
          continue;
        const d = Math.hypot(m.x - st.x, m.z - st.z);
        if (d <= bestD) {
          bestD = d;
          best = m;
        }
      }
      return best;
    }
    _findNearestEnemyHeroInStructure(st) {
      let best = null;
      let bestD = st.range;
      for (let i = 0;i < this.heroes.length; i++) {
        const h = this.heroes[i];
        if (!h.alive || h.team === st.team || !this.isUnitVisibleToTeam(h, st.team))
          continue;
        const d = Math.hypot(h.x - st.x, h.z - st.z);
        if (d <= bestD) {
          bestD = d;
          best = h;
        }
      }
      return best;
    }
    _stepProjectiles(dt) {
      for (let i = 0;i < this.projectiles.length; i++) {
        const pr2 = this.projectiles[i];
        if (!pr2.active)
          continue;
        pr2.age += dt;
        if (pr2.age >= pr2.maxAge) {
          pr2.active = false;
          continue;
        }
        if (pr2.homingTarget) {
          if (!pr2.homingTarget.alive) {
            pr2.active = false;
            continue;
          }
          const tx2 = pr2.homingTarget.x;
          const ty2 = (pr2.homingTarget.airborneY || 0) + 1.1;
          const tz = pr2.homingTarget.z;
          const dx2 = tx2 - pr2.x;
          const dy2 = ty2 - pr2.y;
          const dz = tz - pr2.z;
          const dist = Math.hypot(dx2, dy2, dz);
          if (dist <= pr2.speed * dt + 0.55) {
            this.applyDamage(pr2.owner, pr2.homingTarget, pr2.dmg, Boolean(pr2.owner && pr2.owner.isHero && pr2.kind !== "tower"));
            pr2.active = false;
            continue;
          }
          pr2.vx = dx2 / dist * pr2.speed;
          pr2.vy = dy2 / dist * pr2.speed;
          pr2.vz = dz / dist * pr2.speed;
          pr2.x += pr2.vx * dt;
          pr2.y += pr2.vy * dt;
          pr2.z += pr2.vz * dt;
          continue;
        }
        pr2.x += pr2.vx * dt;
        pr2.z += pr2.vz * dt;
        for (let hIdx = 0;hIdx < this.heroes.length; hIdx++) {
          const h = this.heroes[hIdx];
          if (!h.alive || h.team === pr2.team)
            continue;
          const bit = 1 << (hIdx & 30);
          if (pr2.pierce && (pr2.hitMask & bit) !== 0)
            continue;
          const d = Math.hypot(h.x - pr2.x, h.z - pr2.z);
          if (d <= pr2.radius + h.radius) {
            this.applyDamage(pr2.owner, h, pr2.dmg, true);
            if (pr2.pierce) {
              pr2.hitMask |= bit;
            } else {
              pr2.active = false;
              break;
            }
          }
        }
        if (!pr2.active)
          continue;
        for (let mIdx = 0;mIdx < this.minions.length; mIdx++) {
          const m = this.minions[mIdx];
          if (!m.alive || m.team === pr2.team)
            continue;
          const d = Math.hypot(m.x - pr2.x, m.z - pr2.z);
          if (d <= pr2.radius + m.radius) {
            this.applyDamage(pr2.owner, m, Math.round(pr2.dmg * 0.85), false);
            if (!pr2.pierce) {
              pr2.active = false;
              break;
            }
            m.x += pr2.vx / pr2.speed * 0.32;
            m.z += pr2.vz / pr2.speed * 0.32;
          }
        }
      }
    }
    _stepDelayedStrikes(dt, renderer) {
      for (let i = 0;i < this.delayedStrikes.length; i++) {
        const ds2 = this.delayedStrikes[i];
        if (!ds2.active)
          continue;
        ds2.timer -= dt;
        if (ds2.followCaster && ds2.caster && ds2.caster.alive) {
          ds2.x = ds2.caster.x;
          ds2.z = ds2.caster.z;
        }
        if (ds2.timer > 0)
          continue;
        ds2.active = false;
        if (ds2.caster && !ds2.caster.alive)
          continue;
        this.vfx.spawnSlash(ds2.x, 0.35, ds2.z, 0, ds2.radius, ds2.color, 0.34, 10, 0);
        this.vfx.spawnBurst(ds2.x, 0.7, ds2.z, ds2.knockupDur > 0 ? 22 : 12, ds2.color, 7.2, 1.2);
        if (ds2.shake > 0 && renderer) {
          renderer.triggerShake(ds2.shake, 0.16);
        }
        for (let hIdx = 0;hIdx < this.heroes.length; hIdx++) {
          const h = this.heroes[hIdx];
          if (!h.alive || h.team === ds2.team)
            continue;
          if (Math.hypot(h.x - ds2.x, h.z - ds2.z) <= ds2.radius + h.radius) {
            this.applyDamage(ds2.caster, h, ds2.dmg, true, ds2.knockupDur > 0);
            if (h.alive) {
              if (ds2.knockupDur > 0) {
                h.stunTimer = Math.max(h.stunTimer, ds2.knockupDur);
                h.airborneVel = 9.6;
                h.airborneY = Math.max(h.airborneY, 0.08);
              }
              if (ds2.slowDur > 0) {
                h.slowTimer = Math.max(h.slowTimer, ds2.slowDur);
                h.slowPct = Math.max(h.slowPct, ds2.slowPct || 0.35);
              }
            }
          }
        }
        for (let mIdx = 0;mIdx < this.minions.length; mIdx++) {
          const m = this.minions[mIdx];
          if (!m.alive || m.team === ds2.team)
            continue;
          if (Math.hypot(m.x - ds2.x, m.z - ds2.z) <= ds2.radius + m.radius) {
            this.applyDamage(ds2.caster, m, ds2.dmg, false);
            if (m.alive && ds2.knockupDur > 0) {
              m.airborneTimer = ds2.knockupDur;
              m.airborneVel = 8.4;
              m.airborneY = 0.06;
            }
          }
        }
      }
    }
    _clampToPlayableBounds(u) {
      if (u.x < -57.5)
        u.x = -57.5;
      if (u.x > 57.5)
        u.x = 57.5;
      if (u.z < -31)
        u.z = -31;
      if (u.z > 31)
        u.z = 31;
      const dLane = distToLane(u.x, u.z);
      if (dLane > 17.5) {
        const targetZ = laneCenterZ(u.x);
        const sign = u.z >= targetZ ? 1 : -1;
        u.z = targetZ + sign * 17.5 * Math.hypot(1, -0.15);
      }
    }
    _resolveCollisions() {
      for (let i = 0;i < this.heroes.length; i++) {
        const a = this.heroes[i];
        if (!a.alive)
          continue;
        for (let j = i + 1;j < this.heroes.length; j++) {
          const b = this.heroes[j];
          if (!b.alive)
            continue;
          const minR = a.radius + b.radius;
          const dx2 = b.x - a.x;
          const dz = b.z - a.z;
          const d2 = dx2 * dx2 + dz * dz;
          if (d2 < minR * minR) {
            const d = Math.sqrt(d2) || 0.01;
            const push = (minR - d) * 0.5;
            const nx2 = dx2 / d;
            const nz = dz / d;
            a.x -= nx2 * push;
            a.z -= nz * push;
            b.x += nx2 * push;
            b.z += nz * push;
          }
        }
        for (let s34 = 0;s34 < this.structures.length; s34++) {
          const st = this.structures[s34];
          if (!st.alive)
            continue;
          const minR = a.radius + st.radius;
          const dx2 = a.x - st.x;
          const dz = a.z - st.z;
          const d2 = dx2 * dx2 + dz * dz;
          if (d2 < minR * minR) {
            const d = Math.sqrt(d2) || 0.01;
            const push = minR - d;
            a.x += dx2 / d * push;
            a.z += dz / d * push;
          }
        }
      }
      for (let i = 0;i < this.minions.length; i++) {
        const a = this.minions[i];
        if (!a.alive)
          continue;
        for (let j = i + 1;j < this.minions.length; j++) {
          const b = this.minions[j];
          if (!b.alive)
            continue;
          const minR = a.radius + b.radius;
          const dx2 = b.x - a.x;
          const dz = b.z - a.z;
          const d2 = dx2 * dx2 + dz * dz;
          if (d2 < minR * minR) {
            const d = Math.sqrt(d2) || 0.01;
            const push = (minR - d) * 0.5;
            const nx2 = dx2 / d;
            const nz = dz / d;
            a.x -= nx2 * push;
            a.z -= nz * push;
            b.x += nx2 * push;
            b.z += nz * push;
          }
        }
        for (let s34 = 0;s34 < this.structures.length; s34++) {
          const st = this.structures[s34];
          if (!st.alive)
            continue;
          const minR = a.radius + st.radius;
          const dx2 = a.x - st.x;
          const dz = a.z - st.z;
          const d2 = dx2 * dx2 + dz * dz;
          if (d2 < minR * minR) {
            const d = Math.sqrt(d2) || 0.01;
            const push = minR - d;
            a.x += dx2 / d * push;
            a.z += dz / d * push;
          }
        }
      }
    }
    updateVisuals(dt, focusX = 0, focusZ = 0, lockTarget = null) {
      const viewerTeam = this.player ? this.player.team : 0;
      this.heroRenderer.update(this.heroes, dt, viewerTeam, focusX, focusZ);
      this.minionRenderer.update(this.minions, dt, focusX, focusZ);
      this.blobShadows.update(this.heroes, this.minions, this.structures, viewerTeam, focusX, focusZ, lockTarget, this.matchTime);
    }
  }
  function lerpAngle(a, b, t) {
    let diff = (b - a + Math.PI) % (Math.PI * 2) - Math.PI;
    if (diff < -Math.PI)
      diff += Math.PI * 2;
    return a + diff * t;
  }

  // apps/moba-3d/src/input/multitouch.js
  class MultiTouchController {
    constructor(hudCanvas, renderer, world, hud, sfx, onExit) {
      this.canvas = hudCanvas;
      this.renderer = renderer;
      this.world = world;
      this.hud = hud;
      this.sfx = sfx;
      this.onExit = onExit;
      this.uiScale = 1;
      this.layout = this._computeLayout(2340, 1080);
      this.activePointers = new Map;
      this.maxConcurrentPointers = 0;
      this.hudDirty = true;
      this.joyPointerId = null;
      this.joyActive = false;
      this.joyOriginX = 250;
      this.joyOriginY = 845;
      this.joyCurX = 250;
      this.joyCurY = 845;
      this.joyVecX = 0;
      this.joyVecZ = 0;
      this.atkPointerId = null;
      this.atkHeld = false;
      this.skillPointerId = null;
      this.aimState = {
        active: false,
        slotKey: "",
        mode: "arrow",
        btnX: 0,
        btnY: 0,
        curX: 0,
        curY: 0,
        startTime: 0,
        maxDragPx: 0,
        dirX: 1,
        dirZ: 0,
        dist: 4,
        maxRange: 9,
        width: 1.2,
        aoeRadius: 3.5,
        canceling: false
      };
      this.viewPointerId = null;
      this.viewLastX = 0;
      this.viewLastY = 0;
      this.minimapPointerId = null;
      this.keysDown = Object.create(null);
      this.refreshLayout();
      this._bindEvents();
    }
    refreshLayout() {
      const W = this.renderer.width;
      const H = this.renderer.height;
      this.layout = this._computeLayout(W, H);
      if (!this.joyActive) {
        this.joyOriginX = this.layout.joyDefault.x;
        this.joyOriginY = this.layout.joyDefault.y;
        this.joyCurX = this.joyOriginX;
        this.joyCurY = this.joyOriginY;
      }
    }
    _computeLayout(W, H) {
      const s34 = Math.min(W / 2340, H / 1080);
      this.uiScale = s34;
      const atkX = W - 205 * s34;
      const atkY = H - 190 * s34;
      return {
        W,
        H,
        s: s34,
        joyMaxRadius: 90 * s34,
        joyDeadzone: 0.1,
        joyDefault: { x: 255 * s34, y: H - 235 * s34 },
        minimap: { x: 34 * s34, y: 36 * s34, w: 320 * s34, h: 192 * s34 },
        buttons: {
          atk: { x: atkX, y: atkY, r: 102 * s34, label: "普攻" },
          s1: { x: atkX - 246 * s34, y: atkY + 52 * s34, r: 68 * s34, label: "1技能" },
          s2: { x: atkX - 184 * s34, y: atkY - 142 * s34, r: 68 * s34, label: "2技能" },
          s3: { x: atkX + 4 * s34, y: atkY - 246 * s34, r: 74 * s34, label: "大招" },
          flash: { x: atkX - 398 * s34, y: H - 102 * s34, r: 48 * s34, label: "闪现" },
          heal: { x: atkX - 522 * s34, y: H - 102 * s34, r: 48 * s34, label: "治疗" },
          recall: { x: atkX - 646 * s34, y: H - 102 * s34, r: 48 * s34, label: "回城" }
        },
        cancelZone: {
          x: W - 210 * s34,
          y: 250 * s34,
          r: 78 * s34
        },
        aimPadRadius: 120 * s34,
        topPills: [
          { id: "hero", x: W - 790 * s34, y: 40 * s34, w: 158 * s34, h: 56 * s34 },
          { id: "mode", x: W - 618 * s34, y: 40 * s34, w: 154 * s34, h: 56 * s34 },
          { id: "quality", x: W - 450 * s34, y: 40 * s34, w: 154 * s34, h: 56 * s34 },
          { id: "mute", x: W - 282 * s34, y: 40 * s34, w: 118 * s34, h: 56 * s34 },
          { id: "exit", x: W - 150 * s34, y: 40 * s34, w: 114 * s34, h: 56 * s34 }
        ],
        restartBtn: {
          x: W * 0.5 - 160 * s34,
          y: H * 0.5 + 110 * s34,
          w: 320 * s34,
          h: 82 * s34
        }
      };
    }
    _bindEvents() {
      const el = this.canvas;
      let usingTouchFallback = false;
      if (typeof window !== "undefined" && "PointerEvent" in window) {
        el.addEventListener("pointerdown", (e) => {
          if (e.preventDefault)
            e.preventDefault();
          if (el.setPointerCapture) {
            try {
              el.setPointerCapture(e.pointerId);
            } catch (_) {}
          }
          const pt = this._clientToCanvas(e.clientX, e.clientY);
          this.handlePointerDown(e.pointerId, pt.x, pt.y);
        }, { passive: false });
        el.addEventListener("pointermove", (e) => {
          if (e.preventDefault)
            e.preventDefault();
          const pt = this._clientToCanvas(e.clientX, e.clientY);
          this.handlePointerMove(e.pointerId, pt.x, pt.y);
        }, { passive: false });
        const onUp = (e) => {
          if (e.preventDefault)
            e.preventDefault();
          const pt = this._clientToCanvas(e.clientX, e.clientY);
          this.handlePointerUp(e.pointerId, pt.x, pt.y, e.type === "pointercancel");
        };
        el.addEventListener("pointerup", onUp, { passive: false });
        el.addEventListener("pointercancel", onUp, { passive: false });
      } else {
        el.addEventListener("touchstart", (e) => {
          usingTouchFallback = true;
          if (e.preventDefault)
            e.preventDefault();
          for (let i = 0;i < e.changedTouches.length; i++) {
            const t = e.changedTouches[i];
            const pt = this._clientToCanvas(t.clientX, t.clientY);
            this.handlePointerDown(t.identifier, pt.x, pt.y);
          }
        }, { passive: false });
        el.addEventListener("touchmove", (e) => {
          if (e.preventDefault)
            e.preventDefault();
          for (let i = 0;i < e.changedTouches.length; i++) {
            const t = e.changedTouches[i];
            const pt = this._clientToCanvas(t.clientX, t.clientY);
            this.handlePointerMove(t.identifier, pt.x, pt.y);
          }
        }, { passive: false });
        const onTouchEnd = (e) => {
          if (e.preventDefault)
            e.preventDefault();
          const canceled = e.type === "touchcancel";
          for (let i = 0;i < e.changedTouches.length; i++) {
            const t = e.changedTouches[i];
            const pt = this._clientToCanvas(t.clientX, t.clientY);
            this.handlePointerUp(t.identifier, pt.x, pt.y, canceled);
          }
        };
        el.addEventListener("touchend", onTouchEnd, { passive: false });
        el.addEventListener("touchcancel", onTouchEnd, { passive: false });
        el.addEventListener("mousedown", (e) => {
          if (usingTouchFallback)
            return;
          const pt = this._clientToCanvas(e.clientX, e.clientY);
          this.handlePointerDown(99, pt.x, pt.y);
        });
        window.addEventListener("mousemove", (e) => {
          if (usingTouchFallback)
            return;
          const pt = this._clientToCanvas(e.clientX, e.clientY);
          this.handlePointerMove(99, pt.x, pt.y);
        });
        window.addEventListener("mouseup", (e) => {
          if (usingTouchFallback)
            return;
          const pt = this._clientToCanvas(e.clientX, e.clientY);
          this.handlePointerUp(99, pt.x, pt.y, false);
        });
      }
      if (typeof window !== "undefined") {
        window.addEventListener("keydown", (e) => {
          const k = (e.key || "").toLowerCase();
          this.keysDown[k] = true;
          this.sfx.unlock();
          const p = this.world.player;
          if (!p)
            return;
          if (k === "j" || k === " ")
            this.world.performBasicAttack(p, null);
          else if (k === "u" || k === "1")
            this.world.castSkill(p, "s1", 0, 0, 0);
          else if (k === "i" || k === "2")
            this.world.castSkill(p, "s2", 0, 0, 0);
          else if (k === "o" || k === "3")
            this.world.castSkill(p, "s3", 0, 0, 0);
          else if (k === "f")
            this.world.castFlash(p, this.joyVecX, this.joyVecZ);
          else if (k === "h")
            this.world.castHeal(p);
          else if (k === "b")
            this.world.startRecall(p);
        });
        window.addEventListener("keyup", (e) => {
          const k = (e.key || "").toLowerCase();
          this.keysDown[k] = false;
        });
      }
    }
    _clientToCanvas(cx2, cy2) {
      const rect = this.canvas.getBoundingClientRect();
      const scaleX = rect.width > 0 ? this.renderer.width / rect.width : 1;
      const scaleY = rect.height > 0 ? this.renderer.height / rect.height : 1;
      return {
        x: (cx2 - rect.left) * scaleX,
        y: (cy2 - rect.top) * scaleY
      };
    }
    handlePointerDown(pid, x, y) {
      this.hudDirty = true;
      this.sfx.unlock();
      this.activePointers.set(pid, { x, y });
      if (this.activePointers.size > this.maxConcurrentPointers) {
        this.maxConcurrentPointers = this.activePointers.size;
      }
      const L = this.layout;
      const p = this.world.player;
      if (this.world.matchResult) {
        const rb = L.restartBtn;
        if (x >= rb.x && x <= rb.x + rb.w && y >= rb.y && y <= rb.y + rb.h) {
          this.sfx.play("ui_tap");
          this.world.initMatch(this.world.teamSize);
          return;
        }
      }
      for (let i = 0;i < L.topPills.length; i++) {
        const pill = L.topPills[i];
        if (x >= pill.x && x <= pill.x + pill.w && y >= pill.y && y <= pill.y + pill.h) {
          this._triggerTopPill(pill.id);
          return;
        }
      }
      const mm = L.minimap;
      if (x >= mm.x && x <= mm.x + mm.w && y >= mm.y && y <= mm.y + mm.h) {
        this.minimapPointerId = pid;
        this.renderer.beginPan();
        this._peekMinimapAt(x, y);
        return;
      }
      const btns = L.buttons;
      if (hitCircle(x, y, btns.atk, 1.08) && this.atkPointerId === null) {
        this.atkPointerId = pid;
        this.atkHeld = true;
        if (p && p.alive)
          this.world.performBasicAttack(p, null);
        return;
      }
      if (hitCircle(x, y, btns.heal, 1.15)) {
        if (p && p.alive)
          this.world.castHeal(p);
        return;
      }
      if (hitCircle(x, y, btns.recall, 1.15)) {
        if (p && p.alive)
          this.world.startRecall(p);
        return;
      }
      if (this.skillPointerId === null && p && p.alive) {
        if (hitCircle(x, y, btns.s1, 1.12) && p.cdS1 <= 0) {
          this._beginSkillAim(pid, "s1", btns.s1, x, y);
          return;
        }
        if (hitCircle(x, y, btns.s2, 1.12) && p.cdS2 <= 0) {
          this._beginSkillAim(pid, "s2", btns.s2, x, y);
          return;
        }
        if (hitCircle(x, y, btns.s3, 1.12) && p.cdS3 <= 0) {
          this._beginSkillAim(pid, "s3", btns.s3, x, y);
          return;
        }
        if (hitCircle(x, y, btns.flash, 1.15) && p.cdFlash <= 0) {
          this._beginSkillAim(pid, "flash", btns.flash, x, y);
          return;
        }
      }
      if (x < L.W * 0.45 && this.joyPointerId === null) {
        const margin = 135 * L.s;
        this.joyPointerId = pid;
        this.joyActive = true;
        this.joyOriginX = Math.max(margin, Math.min(L.W * 0.42, x));
        this.joyOriginY = Math.max(mm.y + mm.h + 70 * L.s, Math.min(L.H - margin, y));
        this.joyCurX = x;
        this.joyCurY = y;
        this._updateJoystickVector();
        return;
      }
      if (this.viewPointerId === null) {
        this.viewPointerId = pid;
        this.viewLastX = x;
        this.viewLastY = y;
        this.renderer.beginPan();
      }
    }
    handlePointerMove(pid, x, y) {
      if (this.activePointers.has(pid)) {
        const entry = this.activePointers.get(pid);
        entry.x = x;
        entry.y = y;
      }
      if (pid === this.joyPointerId) {
        const maxR = this.layout.joyMaxRadius;
        const dx2 = x - this.joyOriginX;
        const dy2 = y - this.joyOriginY;
        const dist = Math.hypot(dx2, dy2);
        if (dist > maxR) {
          this.joyCurX = this.joyOriginX + dx2 / dist * maxR;
          this.joyCurY = this.joyOriginY + dy2 / dist * maxR;
        } else {
          this.joyCurX = x;
          this.joyCurY = y;
        }
        this._updateJoystickVector();
        return;
      }
      if (pid === this.skillPointerId && this.aimState.active) {
        this._updateSkillAim(x, y);
        return;
      }
      if (pid === this.minimapPointerId) {
        this._peekMinimapAt(x, y);
        return;
      }
      if (pid === this.viewPointerId) {
        const dx2 = x - this.viewLastX;
        const dy2 = y - this.viewLastY;
        this.viewLastX = x;
        this.viewLastY = y;
        this.renderer.addPanDelta(dx2, dy2);
      }
    }
    handlePointerUp(pid, x, y, isCancel) {
      this.hudDirty = true;
      this.activePointers.delete(pid);
      if (pid === this.joyPointerId) {
        this.joyPointerId = null;
        this.joyActive = false;
        this.joyVecX = 0;
        this.joyVecZ = 0;
        this.joyOriginX = this.layout.joyDefault.x;
        this.joyOriginY = this.layout.joyDefault.y;
        this.joyCurX = this.joyOriginX;
        this.joyCurY = this.joyOriginY;
        return;
      }
      if (pid === this.atkPointerId) {
        this.atkPointerId = null;
        this.atkHeld = false;
        return;
      }
      if (pid === this.skillPointerId) {
        this.skillPointerId = null;
        if (this.aimState.active) {
          this._updateSkillAim(x, y);
          const shouldCancel = isCancel || this.aimState.canceling;
          const p = this.world.player;
          if (!shouldCancel && p && p.alive) {
            const isShortTap = performance.now() - this.aimState.startTime < 195 && this.aimState.maxDragPx < 20 * this.uiScale;
            if (this.aimState.slotKey === "flash") {
              if (isShortTap) {
                this.world.castFlash(p, this.joyVecX, this.joyVecZ);
              } else {
                this.world.castFlash(p, this.aimState.dirX, this.aimState.dirZ);
              }
            } else if (isShortTap) {
              this.world.castSkill(p, this.aimState.slotKey, 0, 0, 0);
            } else {
              this.world.castSkill(p, this.aimState.slotKey, this.aimState.dirX, this.aimState.dirZ, this.aimState.dist);
            }
          }
          this.aimState.active = false;
          this.aimState.canceling = false;
        }
        return;
      }
      if (pid === this.minimapPointerId) {
        this.minimapPointerId = null;
        this.renderer.endPan();
        return;
      }
      if (pid === this.viewPointerId) {
        this.viewPointerId = null;
        this.renderer.endPan();
      }
    }
    _beginSkillAim(pid, slotKey, btn, x, y) {
      const p = this.world.player;
      this.skillPointerId = pid;
      const aim = this.aimState;
      aim.active = true;
      aim.slotKey = slotKey;
      aim.btnX = btn.x;
      aim.btnY = btn.y;
      aim.curX = x;
      aim.curY = y;
      aim.startTime = performance.now();
      aim.maxDragPx = 0;
      aim.canceling = false;
      if (slotKey === "flash") {
        aim.mode = "dash";
        aim.maxRange = 6.2;
        aim.aoeRadius = 1.4;
        aim.width = 1;
      } else {
        const spec = getSkillSpec(p.classId, slotKey);
        aim.mode = spec.aimMode;
        aim.maxRange = spec.maxRange;
        aim.width = spec.width || 1.25;
        aim.aoeRadius = spec.aoeRadius || 3.2;
      }
      const autoT = this.world.findBestVisibleEnemyHero(p, aim.maxRange + 2);
      if (autoT) {
        const dx2 = autoT.x - p.x;
        const dz = autoT.z - p.z;
        const dl2 = Math.hypot(dx2, dz) || 1;
        aim.dirX = dx2 / dl2;
        aim.dirZ = dz / dl2;
        aim.dist = Math.min(aim.maxRange, dl2);
      } else {
        aim.dirX = Math.sin(p.facing);
        aim.dirZ = Math.cos(p.facing);
        aim.dist = aim.maxRange * 0.78;
      }
    }
    _updateSkillAim(x, y) {
      const aim = this.aimState;
      aim.curX = x;
      aim.curY = y;
      const dx2 = x - aim.btnX;
      const dy2 = y - aim.btnY;
      const dragPx = Math.hypot(dx2, dy2);
      if (dragPx > aim.maxDragPx)
        aim.maxDragPx = dragPx;
      const cz = this.layout.cancelZone;
      aim.canceling = Math.hypot(x - cz.x, y - cz.y) <= cz.r * 1.12;
      if (dragPx > 14 * this.uiScale) {
        aim.dirX = dx2 / dragPx;
        aim.dirZ = dy2 / dragPx;
        const norm = Math.min(1, dragPx / this.layout.aimPadRadius);
        aim.dist = Math.max(1.2, norm * aim.maxRange);
      }
    }
    _updateJoystickVector() {
      const maxR = this.layout.joyMaxRadius;
      const dx2 = (this.joyCurX - this.joyOriginX) / maxR;
      const dy2 = (this.joyCurY - this.joyOriginY) / maxR;
      const mag = Math.min(1, Math.hypot(dx2, dy2));
      if (mag <= this.layout.joyDeadzone) {
        this.joyVecX = 0;
        this.joyVecZ = 0;
      } else {
        const eff = (mag - this.layout.joyDeadzone) / (1 - this.layout.joyDeadzone);
        const inv = 1 / (Math.hypot(dx2, dy2) || 1);
        this.joyVecX = dx2 * inv * eff;
        this.joyVecZ = dy2 * inv * eff;
      }
    }
    _peekMinimapAt(sx2, sy2) {
      const mm = this.layout.minimap;
      const u = Math.max(0, Math.min(1, (sx2 - mm.x) / mm.w));
      const v = Math.max(0, Math.min(1, (sy2 - mm.y) / mm.h));
      const wx2 = (u - 0.5) * 118;
      const wz = (v - 0.5) * 66;
      const p = this.world.player;
      if (p) {
        this.renderer.panOffsetX = wx2 - p.x;
        this.renderer.panOffsetZ = wz - p.z;
      }
    }
    _triggerTopPill(id2) {
      this.hudDirty = true;
      this.sfx.play("ui_tap");
      if (id2 === "hero") {
        this.world.cyclePlayerClass();
      } else if (id2 === "mode") {
        this.world.toggleStressMode();
      } else if (id2 === "quality") {
        const q = this.renderer.toggleQuality();
        this.hud.pushBanner(q > 0.9 ? "画质：高清 1.0x (原生物理分辨率)" : "画质：流畅 0.75x (团战满帧优先)", "#38e8ff", 1.5);
      } else if (id2 === "mute") {
        this.sfx.toggleMuted();
      } else if (id2 === "exit") {
        if (this.onExit)
          this.onExit();
      }
    }
    applyToPlayer() {
      const p = this.world.player;
      if (!p || !p.alive)
        return;
      let mx2 = this.joyVecX;
      let mz = this.joyVecZ;
      if (!this.joyActive) {
        let kx2 = 0;
        let kz = 0;
        if (this.keysDown["a"] || this.keysDown["arrowleft"])
          kx2 -= 1;
        if (this.keysDown["d"] || this.keysDown["arrowright"])
          kx2 += 1;
        if (this.keysDown["w"] || this.keysDown["arrowup"])
          kz -= 1;
        if (this.keysDown["s"] || this.keysDown["arrowdown"])
          kz += 1;
        const kl2 = Math.hypot(kx2, kz);
        if (kl2 > 0) {
          mx2 = kx2 / kl2;
          mz = kz / kl2;
        }
      }
      p.moveInputX = mx2;
      p.moveInputZ = mz;
      if (this.atkHeld || this.keysDown["j"] || this.keysDown[" "]) {
        this.world.performBasicAttack(p, null);
      }
    }
  }
  function hitCircle(x, y, c, pad = 1) {
    const dx2 = x - c.x;
    const dy2 = y - c.y;
    const r = c.r * pad;
    return dx2 * dx2 + dy2 * dy2 <= r * r;
  }

  // apps/moba-3d/src/ui/hud.js
  var MAX_FLOATING_TEXTS = 32;
  var MAX_KILL_FEED = 4;
  var TAU = Math.PI * 2;
  var _projTmp = { x: 0, y: 0, visible: false };
  var _visStructures = [];
  var _visHeroes = [];
  var _visMinions = [];
  var _activeKillRows = [];
  var _skillSlots = [
    { btn: null, sub: "", glyph: "", cdRem: 0, cdMax: 1, accent: "", pressed: false, gold: false },
    { btn: null, sub: "", glyph: "", cdRem: 0, cdMax: 1, accent: "", pressed: false, gold: false },
    { btn: null, sub: "", glyph: "", cdRem: 0, cdMax: 1, accent: "", pressed: false, gold: false },
    { btn: null, sub: "", glyph: "", cdRem: 0, cdMax: 1, accent: "", pressed: false, gold: false },
    { btn: null, sub: "", glyph: "", cdRem: 0, cdMax: 1, accent: "", pressed: false, gold: false },
    { btn: null, sub: "", glyph: "", cdRem: 0, cdMax: 1, accent: "", pressed: false, gold: false },
    { btn: null, sub: "", glyph: "", cdRem: 0, cdMax: 1, accent: "", pressed: false, gold: false }
  ];
  function gpuFillRect(ctx, x, y, w2, h) {
    if (!(w2 > 0.25 && h > 0.25))
      return;
    ctx.fillRect(x, y, w2, h);
  }
  function gpuStrokeRect(ctx, x, y, w2, h) {
    if (!(w2 > 0.25 && h > 0.25))
      return;
    ctx.strokeRect(x, y, w2, h);
  }
  function gpuFillCircle(ctx, cx2, cy2, r, fillStyle) {
    if (!(r > 0.5))
      return;
    ctx.fillStyle = fillStyle;
    ctx.beginPath(0);
    ctx.arc(cx2, cy2, r, 0, TAU, false, 0);
    ctx.fill();
  }
  function gpuRingCircle(ctx, cx2, cy2, r, rimW, rimColor, innerColor) {
    gpuFillCircle(ctx, cx2, cy2, r, rimColor);
    gpuFillCircle(ctx, cx2, cy2, Math.max(1, r - rimW), innerColor);
  }
  function gpuPanel(ctx, x, y, w2, h, fillColor, borderColor, lineW) {
    if (!(w2 > 0.25 && h > 0.25))
      return;
    ctx.fillStyle = fillColor;
    ctx.fillRect(x, y, w2, h);
    if (borderColor && lineW > 0) {
      ctx.strokeStyle = borderColor;
      ctx.lineWidth = lineW;
      ctx.strokeRect(x, y, w2, h);
    }
  }
  function gpuLineSegment(ctx, x02, y02, x1, y1, thickness, color) {
    const dx2 = x1 - x02;
    const dy2 = y1 - y02;
    const len = Math.hypot(dx2, dy2);
    if (!(len >= 1 && thickness > 0.25))
      return;
    ctx.save();
    ctx.translate(x02, y02);
    ctx.rotate(Math.atan2(dy2, dx2));
    ctx.fillStyle = color;
    ctx.fillRect(0, -thickness * 0.5, len, thickness);
    ctx.restore();
  }

  class HudOverlay {
    constructor(hudCanvas, renderer, options = {}) {
      this.canvas = hudCanvas;
      this.ctx = hudCanvas.getContext("2d");
      this.renderer = renderer;
      this.hudScale = options.hudScale || 0.5;
      this._hudLayout = null;
      this._hudLayoutKey = "";
      this.floats = [];
      for (let i = 0;i < MAX_FLOATING_TEXTS; i++) {
        this.floats.push({
          active: false,
          wx: 0,
          wy: 0,
          wz: 0,
          sx: 0,
          sy: 0,
          alpha: 1,
          text: "",
          color: "#ffffff",
          big: false,
          age: 0,
          dur: 0.78,
          jitterX: 0
        });
      }
      this._floatCursor = 0;
      this.bannerText = "欢迎来到王者峡谷 · 摧毁敌方水晶获胜！";
      this.bannerColor = "#f5d487";
      this.bannerTimer = 2.8;
      this.killFeed = [];
      for (let i = 0;i < MAX_KILL_FEED; i++) {
        this.killFeed.push({ active: false, killer: "", victim: "", allyKill: true, timer: 0 });
      }
      this._lastTelemetrySeq = -1;
      this._telFpsStr = "60";
      this._telP95Str = "16ms";
      this._telDcStr = "18";
      this._telTrisStr = "28k";
      this._telResStr = "2340x1080";
      this._lastClockSec = -1;
      this._cachedClockStr = "00:00";
      this._cachedFontScale = -1;
      this.fonts = {};
      this._btnFontCache = new Map;
      this.resize();
    }
    resize() {
      this.hudScale = this.renderer.width > 1400 ? 0.5 : 1;
      this.canvas.width = Math.max(320, Math.round(this.renderer.width * this.hudScale));
      this.canvas.height = Math.max(180, Math.round(this.renderer.height * this.hudScale));
      this._hudLayout = null;
      this._hudLayoutKey = "";
      this._lastTelemetrySeq = -1;
      this._cachedFontScale = -1;
      this._btnFontCache.clear();
    }
    _getHudLayout(input) {
      const W = this.canvas.width;
      const H = this.canvas.height;
      const key = W + "x" + H;
      if (this._hudLayout && this._hudLayoutKey === key)
        return this._hudLayout;
      this._hudLayoutKey = key;
      this._hudLayout = this.hudScale === 1 ? input.layout : input._computeLayout(W, H);
      return this._hudLayout;
    }
    _ensureFonts(s34) {
      if (this._cachedFontScale === s34)
        return;
      this._cachedFontScale = s34;
      this._btnFontCache.clear();
      this.fonts = {
        f14b: "bold " + Math.round(14 * s34) + "px sans-serif",
        f14m: "bold " + Math.round(14 * s34) + "px monospace",
        f15: Math.round(15 * s34) + "px sans-serif",
        f15b: "bold " + Math.round(15 * s34) + "px sans-serif",
        f16b: "bold " + Math.round(16 * s34) + "px sans-serif",
        f18b: "bold " + Math.round(18 * s34) + "px sans-serif",
        f20b: "bold " + Math.round(20 * s34) + "px sans-serif",
        f20m: "bold " + Math.round(20 * s34) + "px monospace",
        f21n: "900 " + Math.round(21 * s34) + "px sans-serif",
        f24b: "bold " + Math.round(24 * s34) + "px sans-serif",
        f27n: "900 " + Math.round(27 * s34) + "px sans-serif",
        f28n: "900 " + Math.round(28 * s34) + "px sans-serif",
        f62n: "900 " + Math.round(62 * s34) + "px sans-serif"
      };
    }
    _getBtnFonts(r) {
      const key = Math.round(r);
      let entry = this._btnFontCache.get(key);
      if (!entry) {
        entry = {
          glyph: "900 " + Math.max(8, Math.round(r * 0.42)) + "px sans-serif",
          sub: "bold " + Math.max(7, Math.round(r * 0.23)) + "px sans-serif",
          cd: "900 " + Math.max(8, Math.round(r * 0.46)) + "px monospace"
        };
        this._btnFontCache.set(key, entry);
      }
      return entry;
    }
    spawnFloatingText(wx2, wy2, wz, text, color = "#ffffff", big = false) {
      const slot = this.floats[this._floatCursor];
      this._floatCursor = (this._floatCursor + 1) % MAX_FLOATING_TEXTS;
      slot.active = true;
      slot.wx = wx2;
      slot.wy = wy2;
      slot.wz = wz;
      slot.text = text;
      slot.color = color;
      slot.big = big;
      slot.age = 0;
      slot.dur = big ? 0.88 : 0.7;
      slot.jitterX = (this._floatCursor % 5 - 2) * 10;
    }
    pushBanner(text, color = "#f5d487", duration = 2.2) {
      this.bannerText = text;
      this.bannerColor = color;
      this.bannerTimer = duration;
    }
    pushKillFeed(killer, victim, allyKill) {
      for (let i = MAX_KILL_FEED - 1;i > 0; i--) {
        const dst = this.killFeed[i];
        const src = this.killFeed[i - 1];
        dst.active = src.active;
        dst.killer = src.killer;
        dst.victim = src.victim;
        dst.allyKill = src.allyKill;
        dst.timer = src.timer;
      }
      const top = this.killFeed[0];
      top.active = true;
      top.killer = killer;
      top.victim = victim;
      top.allyKill = allyKill;
      top.timer = 4.5;
    }
    render(dt, world, input, stats, sfx) {
      const ctx = this.ctx;
      const W = this.canvas.width;
      const H = this.canvas.height;
      if (!(W > 0 && H > 0))
        return;
      const L = this._getHudLayout(input);
      const s34 = L.s;
      this._ensureFonts(s34);
      ctx.clearRect(0, 0, W, H);
      this._drawOverheadBars(ctx, world, s34);
      this._drawFloatingTexts(ctx, dt, s34);
      this._drawMinimap(ctx, world, L.minimap, s34);
      this._drawScoreboard(ctx, world, W, s34);
      this._drawTopControlsAndTelemetry(ctx, world, input, L, stats, sfx);
      this._drawKillFeed(ctx, dt, L.minimap, s34);
      this._drawJoystick(ctx, input, L);
      this._drawSkillWheel(ctx, world, input, L);
      this._drawCenterBanners(ctx, dt, world, W, H, s34);
      this._drawOverlays(ctx, world, L, W, H, s34);
    }
    _drawOverheadBars(ctx, world, s34) {
      const viewerTeam = world.player ? world.player.team : 0;
      const fx2 = this.renderer.focusX;
      const fz = this.renderer.focusZ;
      const hs2 = this.hudScale;
      _visMinions.length = 0;
      const mbw = 46 * s34;
      const mbh = 6 * s34;
      for (let i = 0;i < world.minions.length; i++) {
        const m = world.minions[i];
        if (!m.alive || m.hp >= m.maxHp)
          continue;
        if (Math.abs(m.x - fx2) > 25 || Math.abs(m.z - fz) > 19)
          continue;
        this.renderer.worldToScreen(m.x, m.groundY + (m.airborneY || 0) + 1.55, m.z, _projTmp);
        if (!_projTmp.visible)
          continue;
        _visMinions.push({
          bx: _projTmp.x * hs2 - mbw * 0.5,
          by: _projTmp.y * hs2,
          w: mbw * Math.max(0, m.hp / m.maxHp),
          team: m.team
        });
      }
      if (_visMinions.length > 0) {
        ctx.fillStyle = "rgba(8, 15, 26, 0.82)";
        for (let i = 0;i < _visMinions.length; i++) {
          const vm = _visMinions[i];
          gpuFillRect(ctx, vm.bx - 1, vm.by - 1, mbw + 2, mbh + 2);
        }
        ctx.fillStyle = "#38bdf8";
        for (let i = 0;i < _visMinions.length; i++) {
          const vm = _visMinions[i];
          if (vm.team === 0)
            gpuFillRect(ctx, vm.bx, vm.by, vm.w, mbh);
        }
        ctx.fillStyle = "#f43f5e";
        for (let i = 0;i < _visMinions.length; i++) {
          const vm = _visMinions[i];
          if (vm.team === 1)
            gpuFillRect(ctx, vm.bx, vm.by, vm.w, mbh);
        }
      }
      _visStructures.length = 0;
      for (let i = 0;i < world.structures.length; i++) {
        const st = world.structures[i];
        if (!st.alive)
          continue;
        if (Math.abs(st.x - fx2) > 30 || Math.abs(st.z - fz) > 24)
          continue;
        const topY = st.kind === "crystal" ? 4.8 : 5.6;
        this.renderer.worldToScreen(st.x, topY, st.z, _projTmp);
        if (!_projTmp.visible)
          continue;
        const sx2 = _projTmp.x * hs2;
        const sy2 = _projTmp.y * hs2;
        const bw = (st.kind === "crystal" ? 168 : 138) * s34;
        const bh2 = 13 * s34;
        const bx2 = sx2 - bw * 0.5;
        const by2 = sy2;
        gpuPanel(ctx, bx2 - 2 * s34, by2 - 2 * s34, bw + 4 * s34, bh2 + 4 * s34, "rgba(7, 13, 24, 0.90)", "#e8c26a", 1.6 * s34);
        ctx.fillStyle = st.team === 0 ? "#22d3ee" : "#fb7185";
        gpuFillRect(ctx, bx2, by2, bw * Math.max(0, st.hp / st.maxHp), bh2);
        _visStructures.push({ name: st.name, x: sx2, y: by2 - 7 * s34 });
      }
      _visHeroes.length = 0;
      for (let i = 0;i < world.heroes.length; i++) {
        const h = world.heroes[i];
        if (!h.alive || !world.isUnitVisibleToTeam(h, viewerTeam))
          continue;
        if (!h.isPlayer && (Math.abs(h.x - fx2) > 25 || Math.abs(h.z - fz) > 19))
          continue;
        this.renderer.worldToScreen(h.x, h.groundY + h.airborneY + 2.58, h.z, _projTmp);
        if (!_projTmp.visible)
          continue;
        const cx2 = _projTmp.x * hs2;
        const by2 = _projTmp.y * hs2;
        const bw = (h.isPlayer ? 136 : 118) * s34;
        const bh2 = (h.isPlayer ? 13 : 11) * s34;
        const bx2 = cx2 - bw * 0.5;
        const badgeS = 24 * s34;
        const badgeX = bx2 - badgeS - 2 * s34;
        const badgeY = by2 + (bh2 + 3 * s34) * 0.5 - badgeS * 0.5;
        _visHeroes.push({
          hero: h,
          cx: cx2,
          bx: bx2,
          by: by2,
          bw,
          bh: bh2,
          hpRatio: Math.max(0, Math.min(1, h.hp / h.maxHp)),
          badgeX,
          badgeY,
          badgeS
        });
      }
      if (_visHeroes.length > 0) {
        ctx.fillStyle = "rgba(7, 13, 23, 0.90)";
        for (let i = 0;i < _visHeroes.length; i++) {
          const v = _visHeroes[i];
          gpuFillRect(ctx, v.bx - 2, v.by - 2, v.bw + 4, v.bh + 6 * s34);
          gpuFillRect(ctx, v.badgeX, v.badgeY, v.badgeS, v.badgeS);
        }
        ctx.fillStyle = "#3b82f6";
        for (let i = 0;i < _visHeroes.length; i++) {
          const v = _visHeroes[i];
          const mpRatio = Math.max(0, Math.min(1, v.hero.mp / v.hero.maxMp));
          gpuFillRect(ctx, v.bx, v.by + v.bh + 1, v.bw * mpRatio, 3.2 * s34);
        }
        ctx.lineWidth = 1.8 * s34;
        for (let i = 0;i < _visHeroes.length; i++) {
          const v = _visHeroes[i];
          const h = v.hero;
          const hpCol = h.isPlayer ? "#22c55e" : h.team === viewerTeam ? "#38bdf8" : "#ef4444";
          const rimCol = h.isPlayer ? "#f5d487" : hpCol;
          ctx.fillStyle = hpCol;
          gpuFillRect(ctx, v.bx, v.by, v.bw * v.hpRatio, v.bh);
          ctx.strokeStyle = rimCol;
          gpuStrokeRect(ctx, v.badgeX, v.badgeY, v.badgeS, v.badgeS);
          if (h.shield > 0) {
            const shW = Math.min(v.bw, h.shield / h.maxHp * v.bw);
            const shX = v.bx + Math.max(0, v.bw * v.hpRatio - shW * 0.5);
            ctx.fillStyle = "rgba(248, 250, 252, 0.90)";
            gpuFillRect(ctx, shX, v.by, Math.min(shW, v.bx + v.bw - shX), v.bh);
          }
        }
        ctx.fillStyle = "rgba(7, 13, 23, 0.72)";
        for (let i = 0;i < _visHeroes.length; i++) {
          const v = _visHeroes[i];
          const stepHp = v.hero.maxHp > 4200 ? 1500 : 1000;
          const ticks = Math.min(4, Math.floor(v.hero.maxHp / stepHp));
          for (let t = 1;t <= ticks; t++) {
            const tx2 = v.bx + t * stepHp / v.hero.maxHp * v.bw;
            if (tx2 < v.bx + v.bw - 2)
              gpuFillRect(ctx, tx2, v.by, 1.5 * s34, v.bh * 0.74);
          }
        }
      }
      if (_visStructures.length > 0) {
        ctx.font = this.fonts.f16b;
        ctx.textAlign = "center";
        ctx.textBaseline = "alphabetic";
        ctx.fillStyle = "#f8fafc";
        for (let i = 0;i < _visStructures.length; i++) {
          const vs2 = _visStructures[i];
          ctx.fillText(vs2.name, vs2.x, vs2.y);
        }
      }
      if (_visHeroes.length > 0) {
        ctx.font = this.fonts.f14b;
        ctx.textAlign = "center";
        ctx.textBaseline = "middle";
        for (let i = 0;i < _visHeroes.length; i++) {
          const v = _visHeroes[i];
          ctx.fillStyle = "#f8fafc";
          ctx.fillText(String(v.hero.level), v.badgeX + v.badgeS * 0.5, v.badgeY + v.badgeS * 0.5 + 0.5);
          if (v.hero.inBush >= 0) {
            ctx.fillStyle = "#86efac";
            ctx.fillText("隐身", v.cx, v.by - 22 * s34);
          }
        }
        ctx.font = this.fonts.f15b;
        ctx.textBaseline = "alphabetic";
        for (let i = 0;i < _visHeroes.length; i++) {
          const v = _visHeroes[i];
          ctx.fillStyle = v.hero.isPlayer ? "#fde68a" : "#e2e8f0";
          ctx.fillText(v.hero.name, v.cx, v.by - 6 * s34);
        }
      }
    }
    _drawFloatingTexts(ctx, dt, s34) {
      const hs2 = this.hudScale;
      let anyNormal = false;
      let anyBig = false;
      for (let i = 0;i < MAX_FLOATING_TEXTS; i++) {
        const f = this.floats[i];
        if (!f.active)
          continue;
        f.age += dt;
        if (f.age >= f.dur) {
          f.active = false;
          continue;
        }
        const t = f.age / f.dur;
        this.renderer.worldToScreen(f.wx, f.wy + t * 1.45, f.wz, _projTmp);
        if (!_projTmp.visible) {
          f.alpha = 0;
          continue;
        }
        f.sx = _projTmp.x * hs2 + f.jitterX * s34;
        f.sy = _projTmp.y * hs2;
        f.alpha = t > 0.65 ? Math.max(0.04, (1 - t) / 0.35) : 1;
        if (f.big)
          anyBig = true;
        else
          anyNormal = true;
      }
      if (!anyNormal && !anyBig)
        return;
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      if (anyNormal) {
        ctx.font = this.fonts.f21n;
        for (let i = 0;i < MAX_FLOATING_TEXTS; i++) {
          const f = this.floats[i];
          if (!f.active || f.big || f.alpha <= 0)
            continue;
          ctx.globalAlpha = f.alpha;
          ctx.fillStyle = f.color;
          ctx.fillText(f.text, f.sx, f.sy);
        }
      }
      if (anyBig) {
        ctx.font = this.fonts.f27n;
        for (let i = 0;i < MAX_FLOATING_TEXTS; i++) {
          const f = this.floats[i];
          if (!f.active || !f.big || f.alpha <= 0)
            continue;
          ctx.globalAlpha = f.alpha;
          ctx.fillStyle = f.color;
          ctx.fillText(f.text, f.sx, f.sy);
        }
      }
      ctx.globalAlpha = 1;
      ctx.textBaseline = "alphabetic";
    }
    _drawMinimap(ctx, world, mm, s34) {
      gpuPanel(ctx, mm.x, mm.y, mm.w, mm.h, "rgba(8, 18, 30, 0.90)", "rgba(232, 194, 106, 0.78)", 2.2 * s34);
      const pad = 8 * s34;
      const minX = mm.x + pad;
      const maxX = mm.x + mm.w - pad;
      const minY = mm.y + pad;
      const maxY = mm.y + mm.h - pad;
      const toMapX = (wx2) => Math.max(minX, Math.min(maxX, mm.x + (wx2 + 60) / 120 * mm.w));
      const toMapY = (wz) => Math.max(minY, Math.min(maxY, mm.y + (wz + 35) / 70 * mm.h));
      gpuLineSegment(ctx, toMapX(-32 * 0.28), toMapY(-31), toMapX(32 * 0.28), toMapY(31), 18 * s34, "rgba(34, 211, 238, 0.28)");
      gpuLineSegment(ctx, toMapX(-52), toMapY(-52 * -0.15), toMapX(52), toMapY(52 * -0.15), 14 * s34, "rgba(148, 163, 184, 0.36)");
      ctx.fillStyle = "rgba(34, 197, 94, 0.54)";
      for (let i = 0;i < world.arena.bushes.length; i++) {
        const b = world.arena.bushes[i];
        gpuFillRect(ctx, toMapX(b.x) - 6 * s34, toMapY(b.z) - 6 * s34, 12 * s34, 12 * s34);
      }
      ctx.fillStyle = "#60a5fa";
      for (let i = 0;i < world.minions.length; i++) {
        const m = world.minions[i];
        if (m.alive && m.team === 0) {
          gpuFillRect(ctx, toMapX(m.x) - 2 * s34, toMapY(m.z) - 2 * s34, 4 * s34, 4 * s34);
        }
      }
      ctx.fillStyle = "#f87171";
      for (let i = 0;i < world.minions.length; i++) {
        const m = world.minions[i];
        if (m.alive && m.team === 1) {
          gpuFillRect(ctx, toMapX(m.x) - 2 * s34, toMapY(m.z) - 2 * s34, 4 * s34, 4 * s34);
        }
      }
      for (let i = 0;i < world.structures.length; i++) {
        const st = world.structures[i];
        if (!st.alive)
          continue;
        const mx2 = toMapX(st.x);
        const my2 = toMapY(st.z);
        const sz = (st.kind === "crystal" ? 13 : 9.5) * s34;
        gpuPanel(ctx, mx2 - sz * 0.5, my2 - sz * 0.5, sz, sz, st.team === 0 ? "#38e8ff" : "#fb7185", "#f5d487", 1.4 * s34);
      }
      const viewerTeam = world.player ? world.player.team : 0;
      for (let i = 0;i < world.heroes.length; i++) {
        const h = world.heroes[i];
        if (!h.alive || !world.isUnitVisibleToTeam(h, viewerTeam))
          continue;
        const mx2 = toMapX(h.x);
        const my2 = toMapY(h.z);
        if (h.isPlayer) {
          gpuRingCircle(ctx, mx2, my2, 8 * s34, 2.2 * s34, "#fde68a", "#22c55e");
        } else {
          gpuFillCircle(ctx, mx2, my2, 5.4 * s34, h.team === 0 ? "#38bdf8" : "#ef4444");
        }
      }
      const camW = 34 * (mm.w / 120);
      const camH = 22 * (mm.h / 70);
      const cx2 = Math.max(mm.x + 2, Math.min(mm.x + mm.w - camW - 2, toMapX(this.renderer.focusX) - camW * 0.5));
      const cy2 = Math.max(mm.y + 2, Math.min(mm.y + mm.h - camH - 2, toMapY(this.renderer.focusZ) - camH * 0.5));
      ctx.strokeStyle = "rgba(255, 255, 255, 0.78)";
      ctx.lineWidth = 1.5 * s34;
      gpuStrokeRect(ctx, cx2, cy2, camW, camH);
    }
    _drawScoreboard(ctx, world, W, s34) {
      const p = world.player;
      const cx2 = W * 0.44;
      const y = 36 * s34;
      const w2 = 440 * s34;
      const h = 62 * s34;
      gpuPanel(ctx, cx2 - w2 * 0.5, y, w2, h, "rgba(8, 16, 28, 0.88)", "rgba(232, 194, 106, 0.62)", 1.8 * s34);
      const wholeSec = Math.floor(world.matchTime);
      if (wholeSec !== this._lastClockSec) {
        this._lastClockSec = wholeSec;
        const mins = Math.floor(wholeSec / 60);
        const secs = wholeSec % 60;
        this._cachedClockStr = (mins < 10 ? "0" + mins : mins) + ":" + (secs < 10 ? "0" + secs : secs);
      }
      ctx.textBaseline = "middle";
      const midY = y + h * 0.5;
      ctx.font = this.fonts.f28n;
      ctx.fillStyle = "#38bdf8";
      ctx.textAlign = "right";
      ctx.fillText(String(world.blueKills), cx2 - 58 * s34, midY);
      ctx.fillStyle = "#f43f5e";
      ctx.textAlign = "left";
      ctx.fillText(String(world.redKills), cx2 + 58 * s34, midY);
      ctx.font = this.fonts.f20m;
      ctx.fillStyle = "#f8fafc";
      ctx.textAlign = "center";
      ctx.fillText(this._cachedClockStr, cx2, midY);
      if (p) {
        ctx.font = this.fonts.f16b;
        ctx.fillStyle = "#cbd5e1";
        ctx.textAlign = "left";
        ctx.fillText("战绩 " + p.kills + "/" + p.deaths + "/" + p.assists, cx2 - w2 * 0.5 + 18 * s34, midY);
        ctx.fillStyle = "#fbbf24";
        ctx.textAlign = "right";
        ctx.fillText(p.gold + "G", cx2 + w2 * 0.5 - 18 * s34, midY);
      }
      ctx.textBaseline = "alphabetic";
    }
    _drawTopControlsAndTelemetry(ctx, world, input, L, stats, sfx) {
      const s34 = L.s;
      const p = world.player;
      const cls = p ? HERO_CLASSES[p.classId] : HERO_CLASSES.warrior;
      const labels = {
        hero: "英雄:" + cls.role,
        mode: world.teamSize === 10 ? "10v10压测" : "5v5团战",
        quality: this.renderer.qualityScale > 0.9 ? "高清1.0x" : "流畅0.75x",
        mute: sfx.muted ? "静音:开" : "音效:开",
        exit: "退出 ✕"
      };
      const tx2 = L.W - 555 * s34;
      const ty2 = 108 * s34;
      const tw = 520 * s34;
      const th2 = 38 * s34;
      for (let i = 0;i < L.topPills.length; i++) {
        const pill = L.topPills[i];
        const isExit = pill.id === "exit";
        const isStress = pill.id === "mode" && world.teamSize === 10;
        const bg2 = isExit ? "rgba(153, 27, 27, 0.88)" : isStress ? "rgba(14, 116, 144, 0.90)" : "rgba(12, 22, 38, 0.88)";
        const border = isExit ? "rgba(248, 113, 113, 0.78)" : "rgba(232, 194, 106, 0.62)";
        gpuPanel(ctx, pill.x, pill.y, pill.w, pill.h, bg2, border, 1.6 * s34);
      }
      gpuPanel(ctx, tx2, ty2, tw, th2, "rgba(7, 13, 23, 0.84)", "rgba(56, 189, 248, 0.35)", 1.2 * s34);
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.font = this.fonts.f18b;
      ctx.fillStyle = "#f8fafc";
      for (let i = 0;i < L.topPills.length; i++) {
        const pill = L.topPills[i];
        ctx.fillText(labels[pill.id], pill.x + pill.w * 0.5, pill.y + pill.h * 0.5);
      }
      if (stats.seq !== this._lastTelemetrySeq) {
        this._lastTelemetrySeq = stats.seq;
        const resW = Math.round(this.renderer.width * this.renderer.qualityScale);
        const resH = Math.round(this.renderer.height * this.renderer.qualityScale);
        this._telFpsStr = String(Math.round(stats.fps));
        this._telP95Str = Math.round(stats.p95Ms) + "ms";
        this._telDcStr = String(stats.drawCalls);
        this._telTrisStr = Math.round(stats.triangles / 1000) + "k";
        this._telResStr = resW + "x" + resH;
      }
      const midY = ty2 + th2 * 0.5;
      ctx.font = this.fonts.f14m;
      ctx.textAlign = "left";
      ctx.fillStyle = "#94a3b8";
      ctx.fillText("FPS:      P95:       DC:     Tris:", tx2 + 12 * s34, midY);
      ctx.fillText(this._telResStr, tx2 + 388 * s34, midY);
      ctx.fillStyle = stats.fps >= 55 ? "#4ade80" : "#fbbf24";
      ctx.fillText(this._telFpsStr, tx2 + 52 * s34, midY);
      ctx.fillText(this._telP95Str, tx2 + 136 * s34, midY);
      ctx.fillText(this._telDcStr, tx2 + 234 * s34, midY);
      ctx.fillText(this._telTrisStr, tx2 + 328 * s34, midY);
      ctx.textBaseline = "alphabetic";
    }
    _drawKillFeed(ctx, dt, mm, s34) {
      _activeKillRows.length = 0;
      for (let i = 0;i < MAX_KILL_FEED; i++) {
        const kf2 = this.killFeed[i];
        if (!kf2.active)
          continue;
        kf2.timer -= dt;
        if (kf2.timer <= 0) {
          kf2.active = false;
          continue;
        }
        _activeKillRows.push(kf2);
      }
      if (_activeKillRows.length === 0)
        return;
      const x = mm.x;
      for (let row = 0;row < _activeKillRows.length; row++) {
        const kf2 = _activeKillRows[row];
        const y = mm.y + mm.h + 16 * s34 + row * 34 * s34;
        gpuPanel(ctx, x, y, 250 * s34, 28 * s34, "rgba(8, 16, 28, 0.82)", kf2.allyKill ? "rgba(56, 232, 255, 0.45)" : "rgba(251, 113, 133, 0.45)", 1.2 * s34);
      }
      ctx.textAlign = "left";
      ctx.textBaseline = "middle";
      ctx.font = this.fonts.f16b;
      for (let row = 0;row < _activeKillRows.length; row++) {
        const kf2 = _activeKillRows[row];
        const y = mm.y + mm.h + 16 * s34 + row * 34 * s34;
        ctx.fillStyle = kf2.allyKill ? "#38e8ff" : "#fb7185";
        ctx.fillText(kf2.killer + " 击杀 " + kf2.victim, x + 12 * s34, y + 14 * s34);
      }
      ctx.textBaseline = "alphabetic";
    }
    _drawJoystick(ctx, input, L) {
      const s34 = L.s;
      const hs2 = this.hudScale;
      const ox2 = input.joyOriginX * hs2;
      const oy2 = input.joyOriginY * hs2;
      const cx2 = input.joyCurX * hs2;
      const cy2 = input.joyCurY * hs2;
      const r = L.joyMaxRadius;
      ctx.globalAlpha = input.joyActive ? 0.92 : 0.52;
      const rimCol = input.joyActive ? "rgba(56, 232, 255, 0.85)" : "rgba(232, 194, 106, 0.68)";
      gpuRingCircle(ctx, ox2, oy2, r, 3 * s34, rimCol, "rgba(10, 20, 36, 0.72)");
      if (input.joyActive && (Math.abs(input.joyVecX) > 0.05 || Math.abs(input.joyVecZ) > 0.05)) {
        gpuLineSegment(ctx, ox2, oy2, cx2, cy2, 4 * s34, "rgba(56, 232, 255, 0.55)");
      }
      gpuRingCircle(ctx, cx2, cy2, 38 * s34, 3 * s34, "#f5d487", input.joyActive ? "#38bdf8" : "#cbd5e1");
      ctx.globalAlpha = 1;
    }
    _setSkillSlot(idx, btn, sub, glyph, cdRem, cdMax, accent, pressed, gold) {
      const sl2 = _skillSlots[idx];
      sl2.btn = btn;
      sl2.sub = sub;
      sl2.glyph = glyph;
      sl2.cdRem = cdRem;
      sl2.cdMax = cdMax;
      sl2.accent = accent;
      sl2.pressed = pressed;
      sl2.gold = gold;
    }
    _drawSkillWheel(ctx, world, input, L) {
      const s34 = L.s;
      const btns = L.buttons;
      const p = world.player;
      if (!p)
        return;
      const s1 = getSkillSpec(p.classId, "s1");
      const s210 = getSkillSpec(p.classId, "s2");
      const s35 = getSkillSpec(p.classId, "s3");
      this._setSkillSlot(0, btns.atk, "普攻", "剑", 0, 1, "#f5d487", input.atkHeld, true);
      this._setSkillSlot(1, btns.s1, s1.name, "1", p.cdS1, s1.cd, "#38e8ff", input.aimState.active && input.aimState.slotKey === "s1", false);
      this._setSkillSlot(2, btns.s2, s210.name, "2", p.cdS2, s210.cd, "#22d3ee", input.aimState.active && input.aimState.slotKey === "s2", false);
      this._setSkillSlot(3, btns.s3, s35.name, "大招", p.cdS3, s35.cd, "#f5d487", input.aimState.active && input.aimState.slotKey === "s3", true);
      this._setSkillSlot(4, btns.flash, "闪现", "闪", p.cdFlash, SUMMONER_SPELLS.flash.cd, "#facc15", input.aimState.active && input.aimState.slotKey === "flash", false);
      this._setSkillSlot(5, btns.heal, "治疗", "愈", p.cdHeal, SUMMONER_SPELLS.heal.cd, "#4ade80", false, false);
      this._setSkillSlot(6, btns.recall, "回城", "归", p.cdRecall, SUMMONER_SPELLS.recall.cd, "#60a5fa", p.recallChannel > 0, false);
      let anyCd = false;
      for (let i = 0;i < 7; i++) {
        const sl2 = _skillSlots[i];
        const btn = sl2.btn;
        const r = btn.r * (sl2.pressed ? 0.94 : 1);
        const rimW = (sl2.gold ? 4.2 : 3) * s34;
        const rimCol = sl2.cdRem > 0 ? "rgba(100, 116, 139, 0.78)" : sl2.gold ? "#f5d487" : sl2.accent;
        const bgCol = sl2.cdRem > 0 ? "#0f1726" : "#0c1a2e";
        if (sl2.cdRem > 0)
          anyCd = true;
        gpuRingCircle(ctx, btn.x, btn.y, r, rimW, rimCol, bgCol);
      }
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      for (let i = 0;i < 7; i++) {
        const sl2 = _skillSlots[i];
        const btn = sl2.btn;
        const r = btn.r * (sl2.pressed ? 0.94 : 1);
        const bf2 = this._getBtnFonts(btn.r);
        ctx.font = bf2.glyph;
        ctx.fillStyle = sl2.cdRem > 0 ? "rgba(148, 163, 184, 0.30)" : sl2.accent;
        ctx.fillText(sl2.glyph, btn.x, btn.y - r * 0.1);
        ctx.font = bf2.sub;
        ctx.fillStyle = sl2.cdRem > 0 ? "rgba(148, 163, 184, 0.44)" : "#f8fafc";
        ctx.fillText(sl2.sub, btn.x, btn.y + r * 0.44);
      }
      if (anyCd) {
        for (let i = 0;i < 7; i++) {
          const sl2 = _skillSlots[i];
          if (!(sl2.cdRem > 0))
            continue;
          const btn = sl2.btn;
          const r = btn.r * (sl2.pressed ? 0.94 : 1);
          const rimW = (sl2.gold ? 4.2 : 3) * s34;
          const frac = Math.min(1, sl2.cdRem / Math.max(0.1, sl2.cdMax));
          gpuFillCircle(ctx, btn.x, btn.y, r - rimW, "rgba(5, 10, 20, 0.70)");
          const barW = r * 1.18;
          const barH = Math.max(3.5 * s34, r * 0.09);
          const barX = btn.x - barW * 0.5;
          const barY = btn.y + r * 0.32;
          ctx.fillStyle = "rgba(30, 41, 59, 0.90)";
          gpuFillRect(ctx, barX, barY, barW, barH);
          ctx.fillStyle = "#38e8ff";
          gpuFillRect(ctx, barX, barY, barW * (1 - frac), barH);
        }
        ctx.fillStyle = "#f8fafc";
        for (let i = 0;i < 7; i++) {
          const sl2 = _skillSlots[i];
          if (!(sl2.cdRem > 0))
            continue;
          const btn = sl2.btn;
          const r = btn.r * (sl2.pressed ? 0.94 : 1);
          const bf2 = this._getBtnFonts(btn.r);
          ctx.font = bf2.cd;
          ctx.fillText(String(Math.ceil(sl2.cdRem)), btn.x, btn.y - r * 0.04);
        }
      }
      ctx.textBaseline = "alphabetic";
      if (input.aimState.active) {
        const aim = input.aimState;
        const hs2 = this.hudScale;
        const abx = aim.btnX * hs2;
        const aby = aim.btnY * hs2;
        const acx = aim.curX * hs2;
        const acy = aim.curY * hs2;
        const accent = aim.canceling ? "#ff3b30" : "#38e8ff";
        gpuRingCircle(ctx, abx, aby, L.aimPadRadius, 2.4 * s34, aim.canceling ? "rgba(255, 59, 48, 0.78)" : "rgba(56, 232, 255, 0.72)", "rgba(14, 30, 52, 0.34)");
        gpuLineSegment(ctx, abx, aby, acx, acy, 3.2 * s34, aim.canceling ? "#ff3b30" : "rgba(56, 232, 255, 0.85)");
        gpuFillCircle(ctx, acx, acy, 24 * s34, accent);
        const cz = L.cancelZone;
        const czR = cz.r * (aim.canceling ? 1.12 : 1);
        gpuRingCircle(ctx, cz.x, cz.y, czR, 3.4 * s34, aim.canceling ? "#fecaca" : "#ef4444", aim.canceling ? "rgba(220, 38, 38, 0.90)" : "rgba(15, 23, 42, 0.86)");
        ctx.font = this.fonts.f20b;
        ctx.fillStyle = "#ffffff";
        ctx.textAlign = "center";
        ctx.textBaseline = "middle";
        ctx.fillText(aim.canceling ? "松手取消" : "取消施法", cz.x, cz.y);
        ctx.textBaseline = "alphabetic";
      }
    }
    _drawCenterBanners(ctx, dt, world, W, H, s34) {
      if (this.bannerTimer > 0) {
        this.bannerTimer = Math.max(0, this.bannerTimer - dt);
        const alpha = Math.min(1, this.bannerTimer * 2.2);
        ctx.globalAlpha = Math.max(0.02, alpha);
        const bw = 620 * s34;
        const bh2 = 58 * s34;
        const bx2 = W * 0.5 - bw * 0.5;
        const by2 = 148 * s34;
        gpuPanel(ctx, bx2, by2, bw, bh2, "rgba(8, 16, 30, 0.90)", this.bannerColor, 2.4 * s34);
        ctx.font = this.fonts.f24b;
        ctx.fillStyle = this.bannerColor;
        ctx.textAlign = "center";
        ctx.textBaseline = "middle";
        ctx.fillText(this.bannerText, W * 0.5, by2 + bh2 * 0.5);
        ctx.globalAlpha = 1;
        ctx.textBaseline = "alphabetic";
      }
      const p = world.player;
      if (p && p.alive && p.recallChannel > 0) {
        const dur = SUMMONER_SPELLS.recall.channelDur;
        const pct = Math.max(0, Math.min(1, 1 - p.recallChannel / dur));
        const bw = 300 * s34;
        const bh2 = 22 * s34;
        const bx2 = W * 0.5 - bw * 0.5;
        const by2 = H - 170 * s34;
        gpuPanel(ctx, bx2, by2, bw, bh2, "rgba(8, 15, 28, 0.88)", "#38e8ff", 1.5 * s34);
        ctx.fillStyle = "#38e8ff";
        gpuFillRect(ctx, bx2 + 2, by2 + 2, (bw - 4) * pct, bh2 - 4);
        ctx.font = this.fonts.f15b;
        ctx.fillStyle = "#ffffff";
        ctx.textAlign = "center";
        ctx.textBaseline = "middle";
        ctx.fillText("正在回城 " + Math.ceil(p.recallChannel) + "s", W * 0.5, by2 - 14 * s34);
        ctx.textBaseline = "alphabetic";
      }
    }
    _drawOverlays(ctx, world, L, W, H, s34) {
      const p = world.player;
      if (p && !p.alive && !world.matchResult) {
        const pw = 360 * s34;
        const ph = 72 * s34;
        gpuPanel(ctx, W * 0.5 - pw * 0.5, H * 0.24, pw, ph, "rgba(15, 23, 42, 0.90)", "#ef4444", 2.2 * s34);
        ctx.font = this.fonts.f24b;
        ctx.fillStyle = "#fca5a5";
        ctx.textAlign = "center";
        ctx.textBaseline = "middle";
        ctx.fillText("阵亡复活倒计时 · " + Math.ceil(p.respawnTimer) + " 秒", W * 0.5, H * 0.24 + ph * 0.5);
        ctx.textBaseline = "alphabetic";
      }
      if (world.matchResult) {
        const won = world.matchResult === "victory";
        ctx.fillStyle = "rgba(5, 10, 20, 0.74)";
        gpuFillRect(ctx, 0, 0, W, H);
        const cw = 720 * s34;
        const ch = 420 * s34;
        const cx2 = W * 0.5 - cw * 0.5;
        const cy2 = H * 0.5 - ch * 0.5;
        gpuPanel(ctx, cx2, cy2, cw, ch, "rgba(10, 20, 36, 0.96)", won ? "#f5d487" : "#ef4444", 3.5 * s34);
        const rb = L.restartBtn;
        gpuPanel(ctx, rb.x, rb.y, rb.w, rb.h, won ? "#e8c26a" : "#38bdf8", "#ffffff", 2 * s34);
        ctx.textAlign = "center";
        ctx.textBaseline = "middle";
        ctx.font = this.fonts.f62n;
        ctx.fillStyle = won ? "#f5d487" : "#f87171";
        ctx.fillText(won ? "胜 利 VICTORY" : "失 败 DEFEAT", W * 0.5, cy2 + 96 * s34);
        if (p) {
          ctx.font = this.fonts.f24b;
          ctx.fillStyle = "#e2e8f0";
          ctx.fillText(p.name + " (LV." + p.level + ")   战绩 " + p.kills + " / " + p.deaths + " / " + p.assists + "   金币 " + p.gold, W * 0.5, cy2 + 190 * s34);
        }
        ctx.font = this.fonts.f20b;
        ctx.fillStyle = "#94a3b8";
        ctx.fillText("总比分  蓝方 " + world.blueKills + " : " + world.redKills + " 红方", W * 0.5, cy2 + 245 * s34);
        ctx.font = this.fonts.f28n;
        ctx.fillStyle = "#0f172a";
        ctx.fillText("再来一局", rb.x + rb.w * 0.5, rb.y + rb.h * 0.5);
        ctx.textBaseline = "alphabetic";
      }
    }
  }

  // apps/moba-3d/src/main.js
  (function bootstrapMoba3D() {
    const glCanvas = document.getElementById("gl");
    const hudCanvas = document.getElementById("hud");
    if (!glCanvas || !hudCanvas)
      return;
    const jsErrors = [];
    window.addEventListener("error", (ev2) => {
      jsErrors.push(String(ev2.message || ev2));
    });
    const sfx = new SfxEngine;
    const renderer = new MobaRenderer(glCanvas, { qualityScale: 1 });
    const textures = createArenaTextures();
    const arena = new CanyonArena(renderer.scene, textures);
    const vfx = new VfxSystem(renderer.scene, textures);
    const hud = new HudOverlay(hudCanvas, renderer);
    const world = new CombatWorld(renderer.scene, arena, vfx, sfx, hud);
    if (world.player) {
      renderer.snapCameraTo(world.player.x, world.player.z);
    }
    (function warmupGpuPipelines() {
      try {
        const fx2 = renderer.focusX;
        const fz = renderer.focusZ;
        const tinyMat = new Ft().makeScale(0.0001, 0.0001, 0.0001);
        tinyMat.setPosition(fx2, 0.2, fz);
        const warmCol = new mt(3729663);
        const instMeshes = [
          ...arena.getStructureInstancedMeshes(),
          world.blobShadows.mesh,
          vfx.slashMesh,
          vfx.circleMesh,
          vfx.pillarMesh,
          vfx.ghostMesh,
          vfx.particleMesh,
          vfx.projMesh,
          ...world.minionRenderer.getInstancedMeshes()
        ];
        for (let i = 0;i < instMeshes.length; i++) {
          const im = instMeshes[i];
          if (!im)
            continue;
          im.setMatrixAt(0, tinyMat);
          im.instanceMatrix.needsUpdate = true;
          if (im.instanceColor) {
            im.setColorAt(0, warmCol);
            im.instanceColor.needsUpdate = true;
          }
          im.count = 1;
        }
        world.heroRenderer.syncRoster(world.heroes);
        vfx.aimGroup.visible = true;
        vfx.aimArrowGroup.visible = true;
        vfx.aimDashGroup.visible = true;
        vfx.aimAoeGroup.visible = true;
        vfx.aimGroup.position.set(fx2, 0, fz);
        renderer.scene.updateMatrixWorld(true);
        arena.update(0.001, world.structures, 0, fx2, fz);
        renderer.renderer.compile(renderer.scene, renderer.camera);
        renderer.renderFrame();
        vfx.aimGroup.position.set(0, 0, 0);
        vfx.aimGroup.visible = false;
        vfx.targetLockRing.visible = false;
        vfx.aimGroup.updateMatrixWorld(true);
        for (let i = 0;i < instMeshes.length; i++) {
          if (instMeshes[i])
            instMeshes[i].count = 0;
        }
        arena._bodyStateKey = "";
        world.updateVisuals(0.001, fx2, fz, null);
        arena.update(0.001, world.structures, 0, fx2, fz);
        renderer.renderFrame();
      } catch (err) {
        jsErrors.push("warmup:" + String(err && err.message || err));
      }
    })();
    let exiting = false;
    function exitToBaizeDesktop() {
      if (exiting)
        return;
      exiting = true;
      sfx.shutdown();
      if (typeof window !== "undefined" && window.baize && typeof window.baize.close === "function") {
        try {
          window.baize.close();
        } catch (_) {}
      } else if (typeof window !== "undefined" && window.__ditingHost && typeof window.__ditingHost.close === "function") {
        try {
          window.__ditingHost.close();
        } catch (_) {}
      }
    }
    const input = new MultiTouchController(hudCanvas, renderer, world, hud, sfx, exitToBaizeDesktop);
    const SAMPLE_CAP = 300;
    const frameSamples = new Float64Array(SAMPLE_CAP);
    const jsSamples = new Float64Array(SAMPLE_CAP);
    const scratchSort = new Float64Array(SAMPLE_CAP);
    let sampleWriteIdx = 0;
    let sampleCount = 0;
    let totalFrames = 0;
    let metricRefreshTimer = 0;
    let hudAccum = 0.06;
    let accumulator = 0;
    let lastWallNow = performance.now();
    const liveStats = {
      seq: 0,
      fps: 60,
      p50Ms: 16.6,
      p95Ms: 16.7,
      jsMs: 2,
      dropPct: 0,
      drawCalls: 0,
      triangles: 0
    };
    function resetTelemetryWindow() {
      lastWallNow = performance.now();
      accumulator = 0;
      sampleWriteIdx = 0;
      sampleCount = 0;
      metricRefreshTimer = 0;
    }
    function handleScreenBlankTransition(blanked) {
      const isBlank = Boolean(blanked);
      sfx.setBlanked(isBlank);
      if (!isBlank) {
        resetTelemetryWindow();
        input.hudDirty = true;
      }
    }
    window.addEventListener("resize", () => {
      renderer.applyViewportSize();
      hud.resize();
      input.refreshLayout();
      input.hudDirty = true;
    });
    window.addEventListener("baize_screen_power", (ev2) => {
      handleScreenBlankTransition(ev2 && ev2.detail && ev2.detail.blanked);
    });
    if (window.baize && typeof window.baize.onEvent === "function") {
      window.baize.onEvent((type, payload) => {
        if (type === "screen_power") {
          handleScreenBlankTransition(payload && payload.blanked);
        } else if (type === "collect_stats" && typeof window.__benchStats === "function") {
          if (window.__ditingHost && typeof window.__ditingHost.call === "function") {
            try {
              window.__ditingHost.call("bench_report", window.__benchStats());
            } catch (_) {}
          }
        }
      });
    }
    document.addEventListener("visibilitychange", () => {
      handleScreenBlankTransition(document.hidden);
    });
    window.addEventListener("pagehide", () => sfx.shutdown());
    window.addEventListener("beforeunload", () => sfx.shutdown());
    function recomputeTelemetry() {
      if (sampleCount === 0)
        return;
      let sum = 0;
      let jsSum = 0;
      let drops = 0;
      for (let i = 0;i < sampleCount; i++) {
        const v = frameSamples[i];
        scratchSort[i] = v;
        sum += v;
        jsSum += jsSamples[i];
        if (v > 20)
          drops++;
      }
      const sub = scratchSort.subarray(0, sampleCount);
      sub.sort();
      liveStats.fps = sum > 0 ? sampleCount * 1000 / sum : 60;
      liveStats.p50Ms = sub[Math.floor(sampleCount * 0.5)];
      liveStats.p95Ms = sub[Math.floor(sampleCount * 0.95)];
      liveStats.jsMs = jsSum / sampleCount;
      liveStats.dropPct = drops * 100 / sampleCount;
      liveStats.seq = liveStats.seq + 1 & 1073741823;
    }
    const FIXED_DT = 1 / 60;
    function frameLoop() {
      if (exiting)
        return;
      const wallNow = performance.now();
      if (window.__baizeScreenBlanked) {
        lastWallNow = wallNow;
        setTimeout(frameLoop, 250);
        return;
      }
      const rawDtMs = wallNow - lastWallNow;
      lastWallNow = wallNow;
      totalFrames++;
      if (totalFrames === 8) {
        sampleWriteIdx = 0;
        sampleCount = 0;
      }
      const frameSec = Math.min(0.1, Math.max(0.001, rawDtMs * 0.001));
      accumulator += frameSec;
      let steps = 0;
      while (accumulator >= FIXED_DT && steps < 3) {
        input.applyToPlayer();
        world.step(FIXED_DT, renderer);
        accumulator -= FIXED_DT;
        steps++;
      }
      if (steps === 3 && accumulator > FIXED_DT) {
        accumulator = 0;
      }
      const p = world.player;
      if (p) {
        renderer.updateCamera(p.x, p.z, frameSec);
      }
      const fx2 = renderer.focusX;
      const fz = renderer.focusZ;
      const lockT = p && p.alive ? world.findPlayerSmartTarget(p.attackRange + 2.8) : null;
      world.updateVisuals(frameSec, fx2, fz, lockT);
      arena.update(frameSec, world.structures, p ? p.team : 0, fx2, fz);
      if (p) {
        vfx.updateAimIndicator(p, input.aimState, world.matchTime);
      }
      vfx.update(frameSec, world.projectiles);
      const renderInfo = renderer.renderFrame();
      liveStats.drawCalls = renderInfo.calls;
      liveStats.triangles = renderInfo.triangles;
      metricRefreshTimer += frameSec;
      if (metricRefreshTimer >= 0.5) {
        metricRefreshTimer = 0;
        recomputeTelemetry();
      }
      hudAccum += frameSec;
      const touchDragging = Boolean(input.joyActive || input.aimState.active || renderer.panActive || input.atkHeld);
      const hudInterval = touchDragging ? 0.05 : 0.12;
      if (input.hudDirty || hudAccum >= hudInterval) {
        input.hudDirty = false;
        hud.render(hudAccum, world, input, liveStats, sfx);
        hudAccum = 0;
      }
      const jsElapsed = performance.now() - wallNow;
      if (totalFrames > 8 && rawDtMs > 0 && rawDtMs < 500) {
        frameSamples[sampleWriteIdx] = rawDtMs;
        jsSamples[sampleWriteIdx] = jsElapsed;
        sampleWriteIdx = (sampleWriteIdx + 1) % SAMPLE_CAP;
        if (sampleCount < SAMPLE_CAP)
          sampleCount++;
      }
      const nextDelay = Math.max(4, Math.min(12, Math.round(12.5 - jsElapsed)));
      setTimeout(frameLoop, nextDelay);
    }
    setTimeout(frameLoop, 1);
    window.__mobaGame = {
      renderer,
      arena,
      vfx,
      hud,
      world,
      input,
      sfx,
      resetTelemetryWindow,
      exitToBaizeDesktop
    };
    window.__benchStats = function() {
      recomputeTelemetry();
      let aliveHeroes = 0;
      let aliveMinions = 0;
      for (let i = 0;i < world.heroes.length; i++)
        if (world.heroes[i].alive)
          aliveHeroes++;
      for (let i = 0;i < world.minions.length; i++)
        if (world.minions[i].alive)
          aliveMinions++;
      const mem = renderer.renderer.info.memory;
      return {
        scene: "moba-3d",
        backend: renderer.backendType,
        webgpu_available: MobaRenderer.hasWebGPUSupport(),
        viewport: renderer.width + "x" + renderer.height,
        quality_scale: renderer.qualityScale,
        team_size: world.teamSize,
        frames: totalFrames,
        fps: +liveStats.fps.toFixed(2),
        p50_ms: +liveStats.p50Ms.toFixed(2),
        p95_ms: +liveStats.p95Ms.toFixed(2),
        js_ms: +liveStats.jsMs.toFixed(2),
        drop_rate_pct: +liveStats.dropPct.toFixed(2),
        draw_calls: liveStats.drawCalls,
        triangles: liveStats.triangles,
        geometries: mem.geometries,
        textures: mem.textures,
        heroes_alive: aliveHeroes,
        minions_alive: aliveMinions,
        blue_kills: world.blueKills,
        red_kills: world.redKills,
        max_concurrent_pointers: input.maxConcurrentPointers,
        audio_backend: sfx.getBackendName(),
        audio_plays: sfx.playCount,
        audio_voice_pool: sfx.voiceGains.length,
        js_errors: jsErrors
      };
    };
  })();
})();
