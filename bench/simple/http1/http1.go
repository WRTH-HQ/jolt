package main

import (
	"bytes"
	"context"
	"encoding/json"
	"fmt"
	"io"
	"math"
	"net"
	"net/http"
	"sort"
	"strings"
	"time"
)

func round2(v float64) float64 { return math.Round(v*100) / 100 }

func pct(sorted []float64, p float64) float64 {
	if len(sorted) == 0 {
		return 0
	}
	idx := int(math.Floor(float64(len(sorted)-1) * p))
	return sorted[idx]
}

func printLatency(bench string, ops, errors, dropped int, elapsedMs float64, lats []float64) {
	sort.Float64s(lats)
	opsSec := 0.0
	if elapsedMs > 0 {
		opsSec = float64(ops) * 1000.0 / elapsedMs
	}
	b, _ := json.Marshal(map[string]any{
		"bench":       bench,
		"ops":         ops,
		"errors":      errors,
		"dropped":     dropped,
		"elapsed_ms":  round2(elapsedMs),
		"ops_per_sec": round2(opsSec),
		"p50_us":      round2(pct(lats, 0.50)),
		"p95_us":      round2(pct(lats, 0.95)),
		"p99_us":      round2(pct(lats, 0.99)),
	})
	fmt.Println(string(b))
}

var itemPad = strings.Repeat("0123456789abcdef", 6)


func benchHttp1() {
	mux := http.NewServeMux()
	mux.HandleFunc("/echo", func(w http.ResponseWriter, r *http.Request) {
		id := r.URL.Query().Get("i")
		if id == "" {
			id = "0"
		}
		w.Header().Set("Content-Type", "application/json")
		fmt.Fprintf(w, `{"ok":true,"id":%s}`, id)
	})
	ln, _ := net.Listen("tcp", "127.0.0.1:0")
	srv := &http.Server{Handler: mux}
	go srv.Serve(ln)
	defer srv.Shutdown(context.Background())

	tr := &http.Transport{MaxIdleConnsPerHost: 4, DisableCompression: true}
	client := &http.Client{Transport: tr}
	base := fmt.Sprintf("http://%s", ln.Addr().String())

	for i := 0; i < 100; i++ {
		resp, err := client.Get(fmt.Sprintf("%s/echo?i=%d", base, i))
		if err == nil {
			io.Copy(io.Discard, resp.Body)
			resp.Body.Close()
		}
	}

	const total = 2000
	errors := 0
	dropped := 0
	lats := make([]float64, 0, total)
	tStart := time.Now()
	for i := 0; i < total; i++ {
		t0 := time.Now()
		resp, err := client.Get(fmt.Sprintf("%s/echo?i=%d", base, i))
		if err != nil {
			dropped++
			errors++
			continue
		}
		body, rerr := io.ReadAll(resp.Body)
		resp.Body.Close()
		lats = append(lats, float64(time.Since(t0).Nanoseconds())/1000.0)
		if rerr != nil {
			dropped++
			errors++
		} else if resp.StatusCode != 200 || !bytes.HasPrefix(body, []byte(`{"ok":true`)) {
			errors++
		}
	}
	elapsedMs := float64(time.Since(tStart).Nanoseconds()) / 1e6
	tr.CloseIdleConnections()
	printLatency("http1", total, errors, dropped, elapsedMs, lats)
}


func main() {
	benchHttp1()
}
