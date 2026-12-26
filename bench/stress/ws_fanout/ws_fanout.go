package main

import (
	"fmt"
	"math"
	"net"
	"net/http"
	"sort"
	"sync"
	"time"

	"github.com/gorilla/websocket"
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


func benchStressWsFanout() {
	const clients = 100
	const msgsPerClient = 80
	const total = clients * msgsPerClient
	upgrader := websocket.Upgrader{}
	mux := http.NewServeMux()
	mux.HandleFunc("/ws", func(w http.ResponseWriter, r *http.Request) {
		conn, err := upgrader.Upgrade(w, r, nil)
		if err != nil {
			return
		}
		defer conn.Close()
		for {
			mt, data, err := conn.ReadMessage()
			if err != nil {
				return
			}
			if err := conn.WriteMessage(mt, data); err != nil {
				return
			}
		}
	})
	ln, _ := net.Listen("tcp", "127.0.0.1:0")
	srv := &http.Server{Handler: mux}
	go srv.Serve(ln)
	url := "ws://" + ln.Addr().String() + "/ws"

	conns := make([]*websocket.Conn, clients)
	for c := 0; c < clients; c++ {
		conn, _, err := websocket.DefaultDialer.Dial(url, nil)
		if err == nil {
			conns[c] = conn
		}
	}

	allLats := make([]float64, total)
	var errCount int64
	var dropCount int64
	var errMu sync.Mutex
	tStart := time.Now()
	var wg sync.WaitGroup
	for c := 0; c < clients; c++ {
		wg.Add(1)
		go func(cid int) {
			defer wg.Done()
			conn := conns[cid]
			if conn == nil {
				errMu.Lock()
				dropCount++
				errCount += msgsPerClient
				errMu.Unlock()
				return
			}
			defer conn.Close()
			payload := fmt.Sprintf("fanout-client-%d-payload-0123456789abcdef", cid)
			localErr := int64(0)
			localDrop := int64(0)
			for i := 0; i < msgsPerClient; i++ {
				t0 := time.Now()
				if err := conn.WriteMessage(websocket.TextMessage, []byte(payload)); err != nil {
					localDrop++
					localErr += int64(msgsPerClient - i)
					break
				}
				_, data, err := conn.ReadMessage()
				allLats[cid*msgsPerClient+i] = float64(time.Since(t0).Nanoseconds()) / 1e3
				if err != nil {
					localDrop++
					localErr += int64(msgsPerClient - i)
					break
				}
				if string(data) != payload {
					localErr++
				}
			}
			if localErr > 0 || localDrop > 0 {
				errMu.Lock()
				errCount += localErr
				dropCount += localDrop
				errMu.Unlock()
			}
		}(c)
	}
	wg.Wait()
	elapsedMs := float64(time.Since(tStart).Nanoseconds()) / 1e6
	srv.Close()
	printLatencyJson("stress_ws_fanout", total, int(errCount), int(dropCount), elapsedMs, allLats)
}


func main() {
	benchStressWsFanout()
}
