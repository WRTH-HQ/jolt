package main

import (
	"fmt"
	"regexp"
	"strings"
	"time"
)

func intersectSorted(a, b []int) []int {
	var out []int
	i, j := 0, 0
	for i < len(a) && j < len(b) {
		if a[i] == b[j] {
			out = append(out, a[i])
			i++
			j++
		} else if a[i] < b[j] {
			i++
		} else {
			j++
		}
	}
	return out
}

func benchTextIndex() {
	baseWords := []string{
		"server", "client", "socket", "latency", "cache", "index", "query", "thread",
		"memory", "buffer", "packet", "stream", "router", "worker", "parser", "engine",
		"metric", "vector", "matrix", "kernel", "signal", "handle", "future", "status",
		"header", "cookie", "crypto", "digest", "cipher", "schema", "record", "bucket",
		"region", "deploy", "commit", "branch", "module", "import", "export", "object",
		"string", "number", "filter", "sorted", "merged", "hashed", "packed", "framed",
		"secure", "verify", "decode", "encode", "listen", "accept", "closed", "active",
		"queued", "failed", "passed", "result", "option", "target", "source", "output",
	}
	vocab := make([]string, 256)
	for i := 0; i < 256; i++ {
		w := baseWords[i%64]
		if i/64 == 0 {
			vocab[i] = w
		} else {
			vocab[i] = fmt.Sprintf("%s%d", w, i/64)
		}
	}
	const numDocs = 40000
	docs := make([]string, numDocs)
	var x uint32 = 1337
	for d := 0; d < numDocs; d++ {
		toks := make([]string, 29)
		for k := 0; k < 28; k++ {
			x = x*1664525 + 1013904223
			w := vocab[(x>>8)%256]
			if x%5 == 0 {
				w = strings.ToUpper(w)
			}
			toks[k] = w
		}
		if d%17 == 0 {
			toks[28] = fmt.Sprintf("err_code=E%d", 100+(d%900))
		} else {
			toks[28] = "ok_status=200"
		}
		docs[d] = strings.Join(toks, " ")
	}

	t0 := time.Now()
	index := make(map[string][]int, 512)
	errRe := regexp.MustCompile(`err_code=e([0-9]+)`)
	regexHits := 0
	totalPostings := 0
	for d := 0; d < numDocs; d++ {
		low := strings.ToLower(docs[d])
		if errRe.MatchString(low) {
			regexHits++
		}
		toks := strings.Split(low, " ")
		seen := make(map[string]struct{}, 32)
		for _, tok := range toks {
			if tok == "" {
				continue
			}
			if _, ok := seen[tok]; ok {
				continue
			}
			seen[tok] = struct{}{}
			index[tok] = append(index[tok], d)
			totalPostings++
		}
	}
	queryHitSum := 0
	for q := 0; q < 2000; q++ {
		p1 := index[vocab[q%64]]
		p2 := index[vocab[(q*7+3)%64]]
		if p1 != nil && p2 != nil {
			queryHitSum += len(intersectSorted(p1, p2))
		}
	}
	elapsedMs := float64(time.Since(t0).Nanoseconds()) / 1e6
	expectedRegex := (numDocs-1)/17 + 1
	errors := 0
	if regexHits != expectedRegex || totalPostings <= 1000000 || queryHitSum <= 0 {
		errors = 1
	}
	fmt.Printf(`{"bench":"text_index","ops":%d,"errors":%d,"elapsed_ms":%.2f,"ops_per_sec":%.2f,"postings":%d,"regex_hits":%d,"query_hits":%d}`+"\n",
		numDocs, errors, elapsedMs, float64(numDocs)*1000.0/elapsedMs, totalPostings, regexHits, queryHitSum)
}


func main() {
	benchTextIndex()
}
