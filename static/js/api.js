const API = {
  getToken() {
    return localStorage.getItem('cc_token') || '';
  },
  setToken(token) {
    localStorage.setItem('cc_token', token);
  },
  clearAuth() {
    localStorage.removeItem('cc_token');
    localStorage.removeItem('cc_user');
  },
  async request(url, options = {}) {
    const headers = { ...(options.headers || {}) };
    const token = this.getToken();
    if (token) {
      headers['Authorization'] = `Bearer ${token}`;
    }
    if (options.body && !(options.body instanceof FormData) && !headers['Content-Type']) {
      headers['Content-Type'] = 'application/json';
    }
    const resp = await fetch(url, { ...options, headers });
    if (resp.status === 401 && !url.includes('/api/auth/login')) {
      this.clearAuth();
      window.location.href = '/login.html';
      throw new Error('Phiên đăng nhập hết hạn');
    }
    const text = await resp.text();
    let data = {};
    try {
      data = text ? JSON.parse(text) : {};
    } catch {
      data = { message: text };
    }
    if (!resp.ok) {
      throw new Error(data.error || data.message || `Lỗi HTTP ${resp.status}`);
    }
    return data;
  },
  get(url) {
    return this.request(url, { method: 'GET' });
  },
  post(url, body) {
    return this.request(url, { method: 'POST', body: body ? JSON.stringify(body) : undefined });
  },
  put(url, body) {
    return this.request(url, { method: 'PUT', body: body ? JSON.stringify(body) : undefined });
  },
  del(url) {
    return this.request(url, { method: 'DELETE' });
  },
  downloadExcel(url) {
    const sep = url.includes('?') ? '&' : '?';
    window.open(`${url}${sep}token=${encodeURIComponent(this.getToken())}`, '_blank');
  }
};
