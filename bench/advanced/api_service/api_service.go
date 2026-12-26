package main

import (
	"bytes"
	"compress/gzip"
	"crypto/hmac"
	"crypto/sha256"
	"encoding/hex"
	"encoding/json"
	"fmt"
	"io"
	"math"
	"net"
	"net/http"
	"sort"
	"strconv"
	"sync"
	"time"
)

func fmt2(v float64) float64 {
	return math.Round(v*100) / 100
}

func pct(sorted []float64, p float64) float64 {
	if len(sorted) == 0 {
		return 0
	}
	return sorted[int(math.Floor(float64(len(sorted)-1)*p))]
}

func printLatencyJson(bench string, ops, errors, dropped int, elapsedMs float64, latsUs []float64) {
	sort.Float64s(latsUs)
	opsSec := 0.0
	if elapsedMs > 0 {
		opsSec = float64(ops) * 1000.0 / elapsedMs
	}
	fmt.Printf(`{"bench":%q,"ops":%d,"errors":%d,"dropped":%d,"elapsed_ms":%.2f,"ops_per_sec":%.2f,"p50_us":%.2f,"p95_us":%.2f,"p99_us":%.2f,"p999_us":%.2f}`+"\n",
		bench, ops, errors, dropped, elapsedMs, opsSec,
		pct(latsUs, 0.5), pct(latsUs, 0.95), pct(latsUs, 0.99), pct(latsUs, 0.999))
}


const apiSecret = "jolt-bench-secret-key"

type ScoreReq struct {
	ID     int       `json:"id"`
	User   string    `json:"user"`
	Values []float64 `json:"values"`
	Tag    string    `json:"tag"`
}

type ScoreResp struct {
	OK        bool    `json:"ok"`
	ID        int     `json:"id"`
	Score     float64 `json:"score"`
	Cached    bool    `json:"cached"`
	SigPrefix string  `json:"sig_prefix"`
}

func hmacHex(secret, data []byte) string {
	mac := hmac.New(sha256.New, secret)
	mac.Write(data)
	return hex.EncodeToString(mac.Sum(nil))
}

func benchApiService() {
	var mu sync.Mutex
	cache := make(map[string]string, 256)
	for i := 0; i < 256; i++ {
		cache[fmt.Sprintf("u%d", i)] = fmt.Sprintf("tier-%d", i%4)
	}
	secretBytes := []byte(apiSecret)

	mux := http.NewServeMux()
	mux.HandleFunc("/api/score", func(w http.ResponseWriter, r *http.Request) {
		raw, _ := io.ReadAll(r.Body)
		r.Body.Close()
		sig := r.Header.Get("x-sig")
		expected := hmacHex(secretBytes, raw)
		if sig != expected {
			http.Error(w, "bad sig", 401)
			return
		}
		var req ScoreReq
		if err := json.Unmarshal(raw, &req); err != nil {
			http.Error(w, "bad json", 400)
			return
		}
		sum := 0.0
		for _, v := range req.Values {
			sum += v
		}
		mu.Lock()
		_, hit := cache[req.User]
		cache[req.User] = strconv.Itoa(req.ID)
		mu.Unlock()
		respBytes, _ := json.Marshal(ScoreResp{
			OK:        true,
			ID:        req.ID,
			Score:     sum,
			Cached:    hit,
			SigPrefix: expected,
		})
		var gzBuf bytes.Buffer
		gw := gzip.NewWriter(&gzBuf)
		gw.Write(respBytes)
		gw.Close()
		w.Header().Set("Content-Type", "application/json")
		w.Header().Set("Content-Encoding", "gzip")
		w.WriteHeader(200)
		w.Write(gzBuf.Bytes())
	})

	ln, _ := net.Listen("tcp", "127.0.0.1:0")
	srv := &http.Server{Handler: mux}
	go srv.Serve(ln)
	base := "http://" + ln.Addr().String() + "/api/score"

	const workers = 64
	const perWorker = 320
	const total = workers * perWorker
	allLats := make([]float64, total)
	var errCount int64
	var dropCount int64
	var errMu sync.Mutex

	tStart := time.Now()
	var wg sync.WaitGroup
	for w := 0; w < workers; w++ {
		wg.Add(1)
		go func(wid int) {
			defer wg.Done()
			tr := &http.Transport{MaxIdleConnsPerHost: 1, DisableCompression: true}
			client := &http.Client{Transport: tr}
			defer tr.CloseIdleConnections()
			localErr := int64(0)
			localDrop := int64(0)
			for i := 0; i < perWorker; i++ {
				id := wid*perWorker + i
				body := []byte(fmt.Sprintf(`{"id":%d,"user":"u%d","values":[1.5,2.5,3.5,4.5],"tag":"prod"}`, id, id%256))
				sig := hmacHex(secretBytes, body)
				req, _ := http.NewRequest("POST", base, bytes.NewReader(body))
				req.Header.Set("Content-Type", "application/json")
				req.Header.Set("x-sig", sig)
				req.Header.Set("Accept-Encoding", "gzip")
				t0 := time.Now()
				resp, err := client.Do(req)
				allLats[id] = float64(time.Since(t0).Nanoseconds()) / 1e3
				if err != nil {
					localDrop++
					localErr++
					continue
				}
				gzRaw, rerr := io.ReadAll(resp.Body)
				resp.Body.Close()
				if rerr != nil {
					localDrop++
					localErr++
					continue
				}
				if resp.StatusCode != 200 {
					localErr++
					continue
				}
				gr, err := gzip.NewReader(bytes.NewReader(gzRaw))
				if err != nil {
					localErr++
					continue
				}
				plain, _ := io.ReadAll(gr)
				gr.Close()
				var parsed ScoreResp
				if err := json.Unmarshal(plain, &parsed); err != nil || !parsed.OK || parsed.ID != id || parsed.Score != 12 {
					localErr++
				}
			}
			if localErr > 0 || localDrop > 0 {
				errMu.Lock()
				errCount += localErr
				dropCount += localDrop
				errMu.Unlock()
			}
		}(w)
	}
	wg.Wait()
	elapsedMs := float64(time.Since(tStart).Nanoseconds()) / 1e6
	srv.Close()
	printLatencyJson("api_service", total, int(errCount), int(dropCount), elapsedMs, allLats)
}


func main() {
	benchApiService()
}
