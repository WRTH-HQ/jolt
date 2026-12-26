package main

import (
	"encoding/json"
	"fmt"
	"math"
	"regexp"
	"strings"
	"time"
)

func round2(v float64) float64 { return math.Round(v*100) / 100 }

func benchRegex() {
	methods := []string{"GET", "POST", "PUT"}
	statuses := []string{"200", "404", "500"}
	var sb strings.Builder
	for i := 0; i < 400; i++ {
		fmt.Fprintf(&sb, "2026-12-21T10:00:01Z INFO req_id=ab12cd%d method=%s path=/api/v1/users/%d status=%s latency=12.4ms ip=192.168.1.%d\n",
			i, methods[i%3], 1000+i, statuses[i%3], i%250)
	}
	corpus := sb.String()
	re := regexp.MustCompile(`method=(GET|POST|PUT)\s+path=/api/v1/users/([0-9]+)\s+status=(200|404|500)`)
	const iters = 50
	errors := 0
	t0 := time.Now()
	for i := 0; i < iters; i++ {
		m := re.FindAllString(corpus, -1)
		if len(m) != 400 {
			errors++
		}
	}
	elapsedMs := float64(time.Since(t0).Nanoseconds()) / 1e6
	b, _ := json.Marshal(map[string]any{
		"bench": "regex", "ops": 20000, "errors": errors,
		"elapsed_ms": round2(elapsedMs), "ops_per_sec": round2(20000.0 * 1000.0 / elapsedMs),
	})
	fmt.Println(string(b))
}


func main() {
	benchRegex()
}
